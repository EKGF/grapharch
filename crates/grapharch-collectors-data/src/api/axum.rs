//! Lexical Axum router expressions; no compilation, macros or application
//! execution.
mod routes;
use {
    super::model::{Api, Findings, Operation, SourceBudget, method},
    anyhow::Result,
    proc_macro2::LineColumn,
    quote::ToTokens,
    routes::{Route, Routes},
    std::collections::BTreeMap,
    syn::{Expr, ExprMethodCall, Item, ItemFn, Stmt},
};

/// Most routers written inside one another. A chain of calls on one router,
/// as long as it may be, is one level.
const MAX_NESTING: usize = 64;

#[derive(Default)]
struct Scan {
    imports:  BTreeMap<String, String>,
    findings: Findings,
}

/// The routers bound to names in one function.
#[derive(Default)]
struct Bindings {
    // bounded: Routes::BYTES in all.
    routers: BTreeMap<String, Routes>,
}

impl Bindings {
    /// Whether `routes` fits beside the other bound routers.
    fn bind(&mut self, name: String, routes: Routes) -> bool {
        self.routers.remove(&name);
        let bound: usize = self.routers.values().map(Routes::bytes).sum();
        let fits = bound + routes.bytes() <= Routes::BYTES;
        if fits {
            self.routers.insert(name, routes);
        }
        fits
    }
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

/// A chain of method calls, `base.first().second()`, in source order. The
/// parser nests the calls, so following them by recursion would take one
/// level for every route of a router.
struct Chain<'a> {
    base:  &'a Expr,
    calls: Vec<&'a ExprMethodCall>, // bounded: calls of a capped source.
}

impl<'a> Chain<'a> {
    fn of(mut base: &'a Expr) -> Self {
        let mut calls = Vec::new();
        loop {
            base = match base {
                Expr::MethodCall(call) => {
                    calls.push(call);
                    &call.receiver
                },
                Expr::Paren(inner) => &inner.expr,
                Expr::Group(inner) => &inner.expr,
                _ => break,
            };
        }
        calls.reverse();
        Self { base, calls }
    }
}

/// One call without the chain it is made on.
fn call_text(call: &ExprMethodCall) -> String {
    format!(
        ".{}({})",
        call.method,
        call.args.to_token_stream()
    )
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

    fn add(&mut self, routes: &mut Routes, route: Route) {
        if !routes.push(route) {
            self.findings.limit(Routes::EXHAUSTED);
        }
    }

    fn middleware(&mut self, call: &ExprMethodCall) {
        self.findings.note(format!(
            "Middleware retained without inferring authentication: {}",
            call_text(call)
        ));
    }

    /// The methods one path answers: `get(list).post(create)`.
    fn methods(&mut self, expr: &Expr, path: &str, out: &mut Routes) {
        let chain = Chain::of(expr);
        let first = match chain.base {
            Expr::Call(call) if call.args.len() == 1 => {
                self.path(&call.func)
                    .and_then(|p| {
                        p.strip_prefix("axum::routing::").map(str::to_owned)
                    })
                    .filter(|name| method(name))
                    .map(|name| Route::new(&name, path, &call.args[0]))
            },
            _ => None,
        };
        match first {
            Some(route) => self.add(out, route),
            None => {
                self.findings.omitted(format!(
                    "Unresolved Axum method router of {path}: {}",
                    chain.base.to_token_stream()
                ))
            },
        }
        for call in chain.calls {
            let name = call.method.to_string();
            if method(&name) && call.args.len() == 1 {
                self.add(out, Route::new(&name, path, &call.args[0]));
            } else if matches!(name.as_str(), "layer" | "route_layer") {
                self.middleware(call);
            } else {
                self.findings.omitted(format!(
                    "Unresolved Axum method router of {path}: {}",
                    call_text(call)
                ));
            }
        }
    }

    /// The routes of a router expression, or `None` when `expr` is not one.
    /// At a limit the routes read so far are returned.
    fn router(
        &mut self,
        expr: &Expr,
        env: &Bindings,
        nesting: usize,
    ) -> Option<Routes> {
        let chain = Chain::of(expr);
        let mut routes = match chain.base {
            Expr::Path(p) => {
                env.routers.get(&p.to_token_stream().to_string())?.clone()
            },
            Expr::Call(c)
                if self.path(&c.func).as_deref() ==
                    Some("axum::Router::new") =>
            {
                Routes::default()
            },
            _ => return None,
        };
        for call in chain.calls {
            if self.findings.is_limited() {
                break
            }
            self.apply(call, &mut routes, env, nesting);
        }
        Some(routes)
    }

    fn nested(
        &mut self,
        expr: &Expr,
        env: &Bindings,
        nesting: usize,
    ) -> Option<Routes> {
        if nesting == MAX_NESTING {
            self.findings.limit(format!(
                "This router nests others more than {MAX_NESTING} deep"
            ));
            return None
        }
        self.router(expr, env, nesting + 1)
    }

    /// What one call does to the routes of its router.
    fn apply(
        &mut self,
        call: &ExprMethodCall,
        routes: &mut Routes,
        env: &Bindings,
        nesting: usize,
    ) {
        let name = call.method.to_string();
        let (prefix, inner) = match (name.as_str(), call.args.len()) {
            ("route", 2) => {
                match literal(&call.args[0]) {
                    Some(path) => self.methods(&call.args[1], &path, routes),
                    None => {
                        self.findings.omitted(format!(
                            "Unresolved Axum route path: {}",
                            call.args.to_token_stream()
                        ))
                    },
                }
                return
            },
            ("nest", 2) => (literal(&call.args[0]), &call.args[1]),
            ("merge", 1) => (Some(String::new()), &call.args[0]),
            ("with_state", _) => return,
            ("layer" | "route_layer", _) => return self.middleware(call),
            _ => {
                self.findings.omitted(format!(
                    "Unresolved Axum router operation: {}",
                    call_text(call)
                ));
                return
            },
        };
        let Some(prefix) = prefix else {
            self.findings.omitted(format!(
                "Unresolved Axum nested router: {}",
                call_text(call)
            ));
            return
        };
        match self.nested(inner, env, nesting) {
            Some(inner) => {
                if !routes.append(prefix.trim_end_matches('/'), inner) {
                    self.findings.limit(Routes::EXHAUSTED);
                }
            },
            None => {
                let kind = if name == "nest" { "nested" } else { "merged" };
                self.findings.omitted(format!(
                    "Unresolved Axum {kind} router: {}",
                    call_text(call)
                ));
            },
        }
    }

    /// The router a function builds: its last router expression.
    fn function(&mut self, function: &ItemFn) -> Option<Routes> {
        self.findings = Findings::default();
        let mut env = Bindings::default();
        let mut selected = None;
        for statement in &function.block.stmts {
            if self.findings.is_limited() {
                break
            }
            match statement {
                Stmt::Local(local) => {
                    if let Some(init) = &local.init &&
                        let syn::Pat::Ident(name) = &local.pat &&
                        let Some(routes) = self.router(&init.expr, &env, 0)
                    {
                        selected = Some(routes.clone());
                        if !env.bind(name.ident.to_string(), routes) {
                            self.findings.limit(Routes::EXHAUSTED);
                        }
                    }
                },
                Stmt::Expr(expr, _) => {
                    if let Some(routes) = self.router(expr, &env, 0) {
                        selected = Some(routes);
                    }
                },
                _ => {},
            }
        }
        selected
    }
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
    let mut budget = SourceBudget::new();
    let mut apis = Vec::new(); // bounded: functions in the capped source.
    for item in &file.items {
        let Item::Fn(function) = item else { continue };
        let Some(routes) = scan.function(function) else {
            continue
        };
        let mut api = Api::new(&function.sig.ident.to_string(), "Axum");
        for route in routes {
            let declaration = file.items.iter().find_map(|i| {
                match i {
                    Item::Fn(f) if f.sig.ident == route.handler => Some(f),
                    _ => None,
                }
            });
            let detail = declaration
                .map(|f| f.sig.to_token_stream().to_string())
                .unwrap_or_else(|| {
                    "Handler declaration unresolved; compiler/type inference \
                     is not executed."
                        .into()
                });
            api.push(
                Operation {
                    method: route.method,
                    path: route.path,
                    handler: route.handler,
                    detail,
                    line: declaration.map_or(0, |f| {
                        let LineColumn { line, .. } =
                            f.sig.ident.span().start();
                        line
                    }),
                    ..Operation::default()
                },
                &mut budget,
            );
        }
        // After the routes: a limit of their expansion must not stop them.
        api.findings.extend(&scan.findings);
        apis.push(api);
    }
    Ok(apis)
}
