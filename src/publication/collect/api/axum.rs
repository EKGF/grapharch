//! Lexical Axum router expressions; no compilation, macros or application
//! execution.
use {
    super::model::{Api, Operation, method},
    anyhow::Result,
    quote::ToTokens,
    std::collections::BTreeMap,
    syn::{Expr, Item, Stmt},
};
type Routes = Vec<(String, String, String)>; // bounded: syntax nodes in a capped source file.
#[derive(Default)]
struct Scan {
    exceeded:    bool,
    imports:     BTreeMap<String, String>,
    diagnostics: Vec<String>,
}
fn imports(
    tree: &syn::UseTree,
    prefix: &str,
    map: &mut BTreeMap<String, String>,
) {
    match tree {
        syn::UseTree::Path(p) => {
            imports(&p.tree, &format!("{prefix}{}::", p.ident), map)
        },
        syn::UseTree::Name(n) => {
            map.insert(
                n.ident.to_string(),
                format!("{prefix}{}", n.ident),
            );
        },
        syn::UseTree::Rename(n) => {
            map.insert(
                n.rename.to_string(),
                format!("{prefix}{}", n.ident),
            );
        },
        syn::UseTree::Group(g) => {
            for item in &g.items {
                imports(item, prefix, map);
            }
        },
        _ => {},
    }
}
impl Scan {
    fn path(&self, expr: &Expr) -> Option<String> {
        let Expr::Path(path) = expr else { return None };
        let mut parts = path.path.segments.iter().map(|s| s.ident.to_string());
        let first = parts.next()?;
        let mut path = self.imports.get(&first).cloned().unwrap_or(first);
        for part in parts {
            path.push_str("::");
            path.push_str(&part);
        }
        Some(path)
    }

    fn methods(
        &mut self,
        expr: &Expr,
        path: &str,
        out: &mut Routes,
        depth: usize,
    ) {
        if depth > 64 {
            self.exceeded = true;
            return
        }
        match expr {
            Expr::Call(call) => {
                if let Some(name) = self.path(&call.func).and_then(|p| {
                    p.strip_prefix("axum::routing::").map(str::to_owned)
                }) && method(&name) &&
                    call.args.len() == 1
                {
                    out.push((
                        name.to_uppercase(),
                        path.into(),
                        call.args[0].to_token_stream().to_string(),
                    ));
                } else {
                    self.diagnostics.push(format!(
                        "Unresolved Axum method router: {}",
                        expr.to_token_stream()
                    ));
                }
            },
            Expr::MethodCall(call)
                if method(&call.method.to_string()) && call.args.len() == 1 =>
            {
                self.methods(&call.receiver, path, out, depth + 1);
                out.push((
                    call.method.to_string().to_uppercase(),
                    path.into(),
                    call.args[0].to_token_stream().to_string(),
                ));
            },
            _ => {
                self.diagnostics.push(format!(
                    "Unresolved Axum method router: {}",
                    expr.to_token_stream()
                ))
            },
        }
    }

    fn router(
        &mut self,
        expr: &Expr,
        env: &BTreeMap<String, Routes>,
        depth: usize,
    ) -> Option<Routes> {
        if depth > 64 {
            self.exceeded = true;
            return None
        }
        let result = match expr {
            Expr::Path(p) => env.get(&p.to_token_stream().to_string()).cloned(),
            Expr::Paren(p) => self.router(&p.expr, env, depth + 1),
            Expr::Call(c)
                if self.path(&c.func).as_deref() ==
                    Some("axum::Router::new") =>
            {
                Some(Vec::new())
            },
            Expr::MethodCall(call) => {
                let mut routes = self.router(&call.receiver, env, depth + 1)?;
                let name = call.method.to_string();
                match name.as_str() {
                    "route" if call.args.len() == 2 => {
                        if let Some(path) = literal(&call.args[0]) {
                            self.methods(&call.args[1], &path, &mut routes, 0);
                        } else {
                            self.diagnostics.push(format!(
                                "Unresolved Axum route path: {}",
                                call.args[0].to_token_stream()
                            ));
                        }
                    },
                    "nest" if call.args.len() == 2 => {
                        if let (Some(prefix), Some(nested)) = (
                            literal(&call.args[0]),
                            self.router(&call.args[1], env, depth + 1),
                        ) {
                            routes.extend(nested.into_iter().map(
                                |(m, p, h)| {
                                    (
                                        m,
                                        format!(
                                            "{}{p}",
                                            prefix.trim_end_matches('/')
                                        ),
                                        h,
                                    )
                                },
                            ));
                        } else {
                            self.diagnostics.push(format!(
                                "Unresolved Axum nested router: {}",
                                call.to_token_stream()
                            ));
                        }
                    },
                    "merge" if call.args.len() == 1 => {
                        if let Some(other) =
                            self.router(&call.args[0], env, depth + 1)
                        {
                            routes.extend(other);
                        } else {
                            self.diagnostics.push(format!(
                                "Unresolved Axum merged router: {}",
                                call.to_token_stream()
                            ));
                        }
                    },
                    "with_state" => {},
                    "layer" | "route_layer" => {
                        self.diagnostics.push(format!(
                            "Middleware retained without inferring \
                             authentication: {}",
                            call.to_token_stream()
                        ))
                    },
                    _ => {
                        self.diagnostics.push(format!(
                            "Unresolved Axum router operation: {}",
                            call.to_token_stream()
                        ))
                    },
                }
                Some(routes)
            },
            _ => None,
        };
        if let Some(routes) = &result &&
            (routes.len() > super::model::MAX_OPERATIONS ||
                routes_bytes(routes) > 32 * 1024 * 1024)
        {
            self.exceeded = true;
            return None
        }
        result
    }
}
fn routes_bytes(routes: &Routes) -> usize {
    routes
        .iter()
        .map(|(m, p, h)| m.len() + p.len() + h.len())
        .sum()
}
fn literal(expr: &Expr) -> Option<String> {
    if let Expr::Lit(syn::ExprLit { lit: syn::Lit::Str(s), .. }) = expr {
        Some(s.value())
    } else {
        None
    }
}
pub(super) fn parse(source: &str) -> Result<Vec<Api>> {
    if !source.contains("axum") {
        return Ok(Vec::new())
    }
    let file = syn::parse_file(source)?;
    let mut scan = Scan::default();
    for item in &file.items {
        if let Item::Use(u) = item {
            imports(&u.tree, "", &mut scan.imports);
        }
    }
    if !scan.imports.values().any(|p| p.starts_with("axum::")) &&
        !source.contains("axum::")
    {
        return Ok(Vec::new())
    }
    let mut api_bytes = 0usize;
    let mut apis = Vec::new(); // bounded: functions in the capped source.
    for item in &file.items {
        let Item::Fn(function) = item else { continue };
        let mut env = BTreeMap::new(); // bounded: local bindings in one function.
        let mut selected = None;
        for statement in &function.block.stmts {
            match statement {
                Stmt::Local(local) => {
                    if let Some(init) = &local.init &&
                        let syn::Pat::Ident(name) = &local.pat &&
                        let Some(routes) = scan.router(&init.expr, &env, 0)
                    {
                        selected = Some(routes.clone());
                        env.insert(name.ident.to_string(), routes);
                        anyhow::ensure!(
                            env.values().map(routes_bytes).sum::<usize>() <=
                                32 * 1024 * 1024,
                            "Axum local router metadata exceeds budget"
                        );
                    }
                },
                Stmt::Expr(expr, _) => {
                    if let Some(routes) = scan.router(expr, &env, 0) {
                        selected = Some(routes);
                    }
                },
                _ => {},
            }
        }
        anyhow::ensure!(
            !scan.exceeded,
            "Axum router expansion exceeds operation, depth or metadata budget"
        );
        if let Some(routes) = selected {
            let mut api = Api::new(&function.sig.ident.to_string(), "Axum");
            api.diagnostics = std::mem::take(&mut scan.diagnostics);
            for (method, path, handler) in routes {
                let declaration = file.items.iter().find_map(|i| {
                    match i {
                        Item::Fn(f) if f.sig.ident == handler => Some(f),
                        _ => None,
                    }
                });
                let detail = declaration
                    .map(|f| f.sig.to_token_stream().to_string())
                    .unwrap_or_else(|| {
                        "Handler declaration unresolved; compiler/type \
                         inference is not executed."
                            .into()
                    });
                api.push(Operation {
                    method,
                    path,
                    handler,
                    detail,
                    line: declaration
                        .map_or(0, |f| f.sig.ident.span().start().line),
                    ..Operation::default()
                })?;
            }
            super::model::charge(&api, &mut api_bytes)?;
            apis.push(api);
        }
    }
    Ok(apis)
}
