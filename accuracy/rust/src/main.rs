use std::io::BufRead;
use syn::punctuated::Punctuated;
use syn::visit::{self, Visit};

struct Walk<'a> {
    file: &'a str,
    caller: Option<String>,
    in_macro: bool,
    out: &'a mut Vec<serde_json::Value>,
}

impl Walk<'_> {
    fn call(&mut self, id: &proc_macro2::Ident) {
        let kind = if self.in_macro { "inside a macro" } else { "code" };
        let name = id.to_string();
        self.out.push(serde_json::json!([self.file, id.span().start().line, name, self.caller, kind]));
    }
    fn named(&mut self, name: &proc_macro2::Ident, inside: impl FnOnce(&mut Self)) {
        let before = self.caller.replace(name.to_string());
        inside(self);
        self.caller = before;
    }
}

macro_rules! named {
    ($($method:ident $ty:ty, $($name:ident).+;)*) => {$(
        fn $method(&mut self, n: &'ast $ty) {
            self.named(&n.$($name).+, |w| visit::$method(w, n));
        }
    )*};
}

impl<'ast> Visit<'ast> for Walk<'_> {
    named! {
        visit_item_fn syn::ItemFn, sig.ident;
        visit_impl_item_fn syn::ImplItemFn, sig.ident;
        visit_trait_item_fn syn::TraitItemFn, sig.ident;
        visit_item_mod syn::ItemMod, ident;
        visit_item_struct syn::ItemStruct, ident;
        visit_item_enum syn::ItemEnum, ident;
        visit_item_trait syn::ItemTrait, ident;
    }
    fn visit_expr_call(&mut self, c: &'ast syn::ExprCall) {
        if let syn::Expr::Path(p) = &*c.func
            && let Some(last) = p.path.segments.last()
        {
            self.call(&last.ident);
        }
        visit::visit_expr_call(self, c);
    }
    fn visit_expr_method_call(&mut self, c: &'ast syn::ExprMethodCall) {
        self.call(&c.method);
        visit::visit_expr_method_call(self, c);
    }
    fn visit_macro(&mut self, m: &'ast syn::Macro) {
        let name = m.path.segments.last().map(|s| s.ident.to_string());
        if matches!(name.as_deref(), Some("quote" | "quote_spanned" | "parse_quote" | "stringify" | "macro_rules")) {
            return;
        }
        let before = std::mem::replace(&mut self.in_macro, true);
        let list = Punctuated::<syn::Expr, syn::Token![,]>::parse_terminated;
        if let Ok(parts) = m.parse_body_with(list) {
            parts.iter().for_each(|e| self.visit_expr(e));
        } else if let Ok(file) = syn::parse2::<syn::File>(m.tokens.clone()) {
            self.visit_file(&file);
        } else {
            self.tokens(m.tokens.clone());
        }
        self.in_macro = before;
    }
}

impl Walk<'_> {
    /// Anything else: a name followed by parentheses is a call.
    fn tokens(&mut self, stream: proc_macro2::TokenStream) {
        use proc_macro2::{Delimiter, TokenTree};
        let all: Vec<TokenTree> = stream.into_iter().collect();
        for (i, token) in all.iter().enumerate() {
            match token {
                TokenTree::Group(group) => self.tokens(group.stream()),
                TokenTree::Ident(id) => {
                    let called = matches!(all.get(i + 1), Some(TokenTree::Group(g)) if g.delimiter() == Delimiter::Parenthesis);
                    let declared = i > 0 && matches!(&all[i - 1], TokenTree::Ident(w) if w == "fn");
                    let keyword = ["if", "while", "match", "return", "in", "let", "else", "pub", "for"];
                    if called && !declared && !keyword.iter().any(|k| id == k) {
                        self.call(id);
                    }
                }
                _ => {}
            }
        }
    }
}

fn main() {
    let root = std::env::args().nth(1).unwrap();
    let mut out = Vec::new();
    for file in std::io::stdin().lock().lines().map(Result::unwrap) {
        let Ok(source) = std::fs::read_to_string(format!("{root}/{file}")) else { continue };
        let Ok(tree) = syn::parse_file(&source) else { continue };
        Walk { file: &file, caller: None, in_macro: false, out: &mut out }.visit_file(&tree);
    }
    println!("{}", serde_json::Value::Array(out));
}
