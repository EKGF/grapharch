//! The routes of one router expression, within a budget.
use {super::super::model::MAX_OPERATIONS, quote::ToTokens, syn::Expr};

#[derive(Clone)]
pub(super) struct Route {
    pub(super) method:  String,
    pub(super) path:    String,
    pub(super) handler: String,
}

impl Route {
    pub(super) fn new(method: &str, path: &str, handler: &Expr) -> Self {
        Self {
            method:  method.to_uppercase(),
            path:    path.into(),
            handler: handler.to_token_stream().to_string(),
        }
    }

    fn bytes(&self) -> usize {
        self.method.len() + self.path.len() + self.handler.len()
    }
}

/// Merging a router into itself doubles its routes, so a short source can
/// name any number of them.
#[derive(Clone, Default)]
pub(super) struct Routes {
    // bounded: MAX_OPERATIONS routes of BYTES in all.
    routes: Vec<Route>,
    bytes:  usize,
}

impl Routes {
    pub(super) const BYTES: usize = 32 * 1024 * 1024;
    pub(super) const EXHAUSTED: &'static str =
        "This router expands to more than 4096 operations or 32 MiB";

    pub(super) fn bytes(&self) -> usize { self.bytes }

    /// Add `route`, unless the budget is spent.
    pub(super) fn push(&mut self, route: Route) -> bool {
        let bytes = self.bytes + route.bytes();
        let fits = self.routes.len() < MAX_OPERATIONS && bytes <= Self::BYTES;
        if fits {
            self.bytes = bytes;
            self.routes.push(route);
        }
        fits
    }

    /// Add the routes of `other` beneath `prefix`, as far as they fit.
    pub(super) fn append(&mut self, prefix: &str, other: Self) -> bool {
        other.routes.into_iter().all(|route| {
            self.push(Route {
                path: format!("{prefix}{}", route.path),
                ..route
            })
        })
    }
}

impl IntoIterator for Routes {
    type IntoIter = std::vec::IntoIter<Route>;
    type Item = Route;

    fn into_iter(self) -> Self::IntoIter { self.routes.into_iter() }
}
