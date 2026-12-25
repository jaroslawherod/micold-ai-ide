//! #2999 (contracts/sender-check.md): every message of the daemon protocol has a sender in product
//! code, or an entry with a reason in [`ALLOWED`].
//!
//! It parses the sources of the three product crates: only an expression that builds a message
//! counts. It lives here because CI runs this crate's tests for a change of any of the three.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use syn::parse::{Parse, ParseStream};
use syn::punctuated::Punctuated;
use syn::spanned::Spanned;
use syn::visit::{self, Visit};
use syn::{Attribute, Block, Expr, Ident, Item, ItemMod, Lit, Macro, Meta, Pat, Token, Type};

/// The enums whose variants are the messages (C1).
const ENUMS: [&str; 3] = ["ClientMsg", "DaemonMsg", "OperationResult"];

/// Messages kept without a sender, each with its reason (C5, contracts/daemon-protocol.md P5).
const ALLOWED: &[(&str, &str)] = &[
    ("ClientMsg::TurnInterrupt", "#3001 gives it a screen"),
    ("ClientMsg::QueueEdit", "#3001 gives it a screen"),
    ("ClientMsg::QueueRemove", "#3001 gives it a screen"),
    ("ClientMsg::QueueTake", "#3001 gives it a screen"),
    ("ClientMsg::QueueRelease", "#3001 gives it a screen"),
    ("ClientMsg::PermissionInput", "#3001 gives it a screen"),
    (
        "ClientMsg::OrchList",
        "the list request of the orchestrator's route for direct clients",
    ),
    (
        "ClientMsg::Goodbye",
        "a direct client ends its session with it",
    ),
];

/// One source file: its path as reported, and its text.
type Source = (String, String);

/// What the sources say about the messages.
#[derive(Default)]
struct Scan {
    /// Each message of the protocol, as `Enum::Variant`.
    messages: BTreeSet<String>,
    /// Each built message, with the places that build it.
    senders: BTreeMap<String, Vec<String>>,
    /// Macros that name a message and could not be read (C4).
    unread: Vec<String>,
}

impl Scan {
    /// Parse `sources`; the declarations are read from the file that ends in `declared_in`.
    fn of(sources: &[Source], declared_in: &str) -> Self {
        let mut scan = Self::default();
        let parsed: Vec<_> = sources
            .iter()
            .map(|(path, text)| {
                let file = syn::parse_file(text).unwrap_or_else(|e| panic!("{path}: {e}"));
                (path, file)
            })
            .collect();
        let test_files: BTreeSet<PathBuf> = parsed
            .iter()
            .flat_map(|(path, file)| test_modules(Path::new(path), &file.items))
            .collect();
        for (path, file) in &parsed {
            if path.ends_with(declared_in) {
                scan.messages.extend(declared(&file.items));
            }
            let path = Path::new(path);
            if test_files.iter().any(|test| path.starts_with(test)) {
                continue;
            }
            Reader {
                file: path.display().to_string(),
                this: None,
                scan: &mut scan,
            }
            .visit_file(file);
        }
        scan
    }

    /// Everything wrong with the messages under `allowed`, all at once (C6).
    fn problems(&self, allowed: &[(&str, &str)]) -> Vec<String> {
        let mut found: Vec<String> = self
            .unread
            .iter()
            .map(|place| format!("macro names a message and cannot be read: {place}"))
            .collect();
        for message in &self.messages {
            let listed = allowed.iter().any(|(name, _)| name == message);
            if !listed && !self.senders.contains_key(message) {
                found.push(format!("no sender: {message}"));
            }
        }
        for (message, reason) in allowed {
            if !self.messages.contains(*message) {
                found.push(format!("allowed but unknown: {message}"));
            } else if let Some(places) = self.senders.get(*message) {
                found.push(format!("allowed but sent: {message}, {}", places[0]));
            }
            if reason.trim().is_empty() {
                found.push(format!("allowed without a reason: {message}"));
            }
        }
        found
    }
}

/// The variants of [`ENUMS`] declared in `items`.
fn declared(items: &[Item]) -> Vec<String> {
    items
        .iter()
        .filter_map(|item| match item {
            Item::Enum(e) if ENUMS.iter().any(|name| e.ident == name) => Some(e),
            _ => None,
        })
        .flat_map(|e| {
            e.variants
                .iter()
                .map(|v| format!("{}::{}", e.ident, v.ident))
        })
        .collect()
}

/// The files and directories of the test-only modules that `items` of `file` declare elsewhere.
fn test_modules(file: &Path, items: &[Item]) -> Vec<PathBuf> {
    let dir = file.parent().expect("a source file is in a directory");
    let own = match file.file_stem().and_then(|s| s.to_str()) {
        Some("mod" | "lib" | "main") | None => dir.to_path_buf(),
        Some(stem) => dir.join(stem),
    };
    items
        .iter()
        .filter_map(|item| match item {
            Item::Mod(m) if m.content.is_none() && only_for_tests(&m.attrs) => Some(m),
            _ => None,
        })
        .flat_map(|m| {
            let named = m.attrs.iter().find_map(|a| match &a.meta {
                Meta::NameValue(nv) if nv.path.is_ident("path") => match &nv.value {
                    Expr::Lit(lit) => match &lit.lit {
                        Lit::Str(s) => Some(dir.join(s.value())),
                        _ => None,
                    },
                    _ => None,
                },
                _ => None,
            });
            match named {
                Some(path) => vec![path],
                None => {
                    let name = m.ident.to_string();
                    vec![own.join(format!("{name}.rs")), own.join(name)]
                }
            }
        })
        .collect()
}

/// Whether an item with `attrs` exists only in a test build (C2).
fn only_for_tests(attrs: &[Attribute]) -> bool {
    attrs.iter().any(|a| {
        let path = a.path();
        path.segments.last().is_some_and(|s| s.ident == "test")
            || (path.is_ident("cfg")
                && a.parse_args::<Meta>()
                    .is_ok_and(|condition| needs_tests(&condition)))
    })
}

/// Whether the `cfg` condition can hold only in a test build.
fn needs_tests(condition: &Meta) -> bool {
    match condition {
        Meta::Path(path) => path.is_ident("test"),
        Meta::NameValue(nv) => {
            nv.path.is_ident("feature")
                && matches!(&nv.value, Expr::Lit(lit) if matches!(&lit.lit, Lit::Str(s)
                    if ["test-support", "test-env"].contains(&s.value().as_str())))
        }
        Meta::List(list) => {
            let Ok(parts) = list.parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)
            else {
                return false;
            };
            if list.path.is_ident("all") {
                parts.iter().any(needs_tests)
            } else {
                list.path.is_ident("any") && parts.iter().all(needs_tests)
            }
        }
    }
}

/// Collects the messages that one file builds.
struct Reader<'s> {
    file: String,
    /// The type of the `impl` block being read, for `Self::Variant`.
    this: Option<String>,
    scan: &'s mut Scan,
}

impl Reader<'_> {
    fn place(&self, at: proc_macro2::Span) -> String {
        format!("{}:{}", self.file, at.start().line)
    }

    fn built(&mut self, path: &syn::Path) {
        let mut names = path.segments.iter().rev().map(|s| s.ident.to_string());
        let (Some(variant), Some(mut of)) = (names.next(), names.next()) else {
            return;
        };
        if of == "Self" {
            of = self.this.clone().unwrap_or(of);
        }
        // `ClientMsg::decode` and the like are functions, not messages.
        if ENUMS.contains(&of.as_str()) && variant.starts_with(char::is_uppercase) {
            let place = self.place(path.span());
            let message = format!("{of}::{variant}");
            self.scan.senders.entry(message).or_default().push(place);
        }
    }
}

/// The body of a macro in one of the shapes this check can read (C4).
enum Body {
    /// `matches!(value, pattern)`: only the value is an expression.
    First(Expr),
    List(Punctuated<Expr, Token![,]>),
    Block(Vec<syn::Stmt>),
    Select(Vec<Expr>),
}

fn body(mac: &Macro) -> Option<Body> {
    let name = &mac.path.segments.last()?.ident;
    if name == "matches" {
        let first = |input: ParseStream| {
            let value: Expr = input.parse()?;
            input.parse::<proc_macro2::TokenStream>()?;
            Ok(value)
        };
        return mac.parse_body_with(first).ok().map(Body::First);
    }
    if name == "select" {
        return mac.parse_body::<Select>().ok().map(|s| Body::Select(s.0));
    }
    if let Ok(list) = mac.parse_body_with(Punctuated::parse_terminated) {
        return Some(Body::List(list));
    }
    mac.parse_body_with(Block::parse_within)
        .ok()
        .map(Body::Block)
}

/// The expressions in the arms of a `tokio::select!`.
struct Select(Vec<Expr>);

impl Parse for Select {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        let mut found = Vec::new();
        if input.peek(Ident) && input.peek2(Token![;]) {
            input.parse::<Ident>()?; // `biased;`
            input.parse::<Token![;]>()?;
        }
        while !input.is_empty() {
            if input.parse::<Option<Token![else]>>()?.is_none() {
                Pat::parse_multi_with_leading_vert(input)?;
                input.parse::<Token![=]>()?;
                found.push(input.parse()?);
                if input.parse::<Option<Token![,]>>()?.is_some() {
                    input.parse::<Token![if]>()?;
                    found.push(input.parse()?);
                }
            }
            input.parse::<Token![=>]>()?;
            found.push(if input.peek(syn::token::Brace) {
                Expr::Block(input.parse()?)
            } else {
                input.parse()?
            });
            input.parse::<Option<Token![,]>>()?;
        }
        Ok(Self(found))
    }
}

/// Whether `tokens` hold the name of one of [`ENUMS`] with a `:` after it.
fn names_a_message(tokens: proc_macro2::TokenStream) -> bool {
    use proc_macro2::TokenTree;
    let mut after_enum = false;
    tokens.into_iter().any(|token| {
        let was = std::mem::take(&mut after_enum);
        match token {
            TokenTree::Group(group) => names_a_message(group.stream()),
            TokenTree::Ident(name) => {
                after_enum = ENUMS.iter().any(|e| name == e);
                false
            }
            TokenTree::Punct(p) => was && p.as_char() == ':',
            TokenTree::Literal(_) => false,
        }
    })
}

/// The attributes of an item, for the kinds that hold code.
fn attrs(item: &Item) -> &[Attribute] {
    match item {
        Item::Const(i) => &i.attrs,
        Item::Fn(i) => &i.attrs,
        Item::Impl(i) => &i.attrs,
        Item::Macro(i) => &i.attrs,
        Item::Mod(ItemMod { attrs, .. }) => attrs,
        Item::Static(i) => &i.attrs,
        Item::Trait(i) => &i.attrs,
        _ => &[],
    }
}

impl<'a> Visit<'a> for Reader<'_> {
    fn visit_item(&mut self, item: &'a Item) {
        if !only_for_tests(attrs(item)) {
            visit::visit_item(self, item);
        }
    }

    fn visit_item_impl(&mut self, item: &'a syn::ItemImpl) {
        let name = match &*item.self_ty {
            Type::Path(p) => p.path.segments.last().map(|s| s.ident.to_string()),
            _ => None,
        };
        let outer = std::mem::replace(&mut self.this, name);
        visit::visit_item_impl(self, item);
        self.this = outer;
    }

    fn visit_impl_item_fn(&mut self, item: &'a syn::ImplItemFn) {
        if !only_for_tests(&item.attrs) {
            visit::visit_impl_item_fn(self, item);
        }
    }

    fn visit_expr_struct(&mut self, expr: &'a syn::ExprStruct) {
        self.built(&expr.path);
        visit::visit_expr_struct(self, expr);
    }

    fn visit_expr_path(&mut self, expr: &'a syn::ExprPath) {
        self.built(&expr.path);
    }

    /// A pattern recognises a message and builds none (C3).
    fn visit_pat(&mut self, _: &'a Pat) {}

    fn visit_macro(&mut self, mac: &'a Macro) {
        match body(mac) {
            Some(Body::First(value)) => self.visit_expr(&value),
            Some(Body::List(list)) => list.iter().for_each(|e| self.visit_expr(e)),
            Some(Body::Block(body)) => body.iter().for_each(|s| self.visit_stmt(s)),
            Some(Body::Select(arms)) => arms.iter().for_each(|e| self.visit_expr(e)),
            None if names_a_message(mac.tokens.clone()) => {
                let place = self.place(mac.span());
                self.scan.unread.push(place);
            }
            None => {}
        }
    }
}

/// The `.rs` files under `dir`, `tests/` and `test_doubles/` left out (C2).
fn rust_files(dir: &Path, into: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display())) {
        let path = entry.unwrap().path();
        if path.is_dir() {
            if !path.ends_with("tests") && !path.ends_with("test_doubles") {
                rust_files(&path, into);
            }
        } else if path.extension().is_some_and(|e| e == "rs") {
            into.push(path);
        }
    }
}

const DECLARED_IN: &str = "protocol/messages.rs";

#[test]
#[ignore = "green when the messages of contracts/daemon-protocol.md P1 and P2 are gone (T021)"]
fn every_message_has_a_sender_or_a_reason() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut files = Vec::new();
    for product in ["micold-core", "micold-daemon", "micold-orchestrator"] {
        rust_files(&crates.join(product).join("src"), &mut files);
    }
    files.sort();
    let sources: Vec<Source> = files
        .iter()
        .map(|path| {
            let name = path.strip_prefix(crates).unwrap().display().to_string();
            (name, std::fs::read_to_string(path).unwrap())
        })
        .collect();
    let scan = Scan::of(&sources, DECLARED_IN);
    // C7: a scan that finds next to nothing is broken, not green.
    assert!(scan.messages.len() >= 50, "{:?}", scan.messages);
    assert!(!scan.senders.is_empty(), "no sender found at all");
    let problems = scan.problems(ALLOWED);
    assert!(
        problems.is_empty(),
        "{} problem(s) with the daemon protocol's messages. Send the message from product code, \
         delete it, or add it to ALLOWED in this file with its reason:\n{}",
        problems.len(),
        problems.join("\n")
    );
}

/// A protocol of two messages, `ClientMsg::A` and `DaemonMsg::B`.
const PROTOCOL: &str = "pub enum ClientMsg { A { n: u8 } }\npub enum DaemonMsg { B(u8) }";

/// The problems of `code` beside [`PROTOCOL`], under `allowed`.
fn problems_in(code: &str, allowed: &[(&str, &str)]) -> Vec<String> {
    problems_of(&[("x/src/code.rs", code)], allowed)
}

fn problems_of(files: &[(&str, &str)], allowed: &[(&str, &str)]) -> Vec<String> {
    let sources: Vec<Source> = std::iter::once(&("x/src/protocol/messages.rs", PROTOCOL))
        .chain(files)
        .map(|(path, text)| ((*path).to_owned(), (*text).to_owned()))
        .collect();
    Scan::of(&sources, DECLARED_IN).problems(allowed)
}

const NONE_SENT: [&str; 2] = ["no sender: ClientMsg::A", "no sender: DaemonMsg::B"];

#[test]
fn an_expression_that_builds_a_message_is_its_sender() {
    let code = "fn f() { send(ClientMsg::A { n: 1 }); let to = Some(1).map(p::DaemonMsg::B); }";
    assert!(problems_in(code, &[]).is_empty());
    let own = "impl ClientMsg { fn a() -> Self { Self::A { n: 1 } } } fn b() { DaemonMsg::B(1); }";
    assert!(problems_in(own, &[]).is_empty());
}

#[test]
fn a_message_that_is_only_recognised_has_no_sender() {
    let code = "/// [`ClientMsg::A`]\nfn f(m: ClientMsg) { // ClientMsg::A { n: 1 }\n\
                match m { ClientMsg::A { .. } => {} }\n\
                if let DaemonMsg::B(_) = d {}\n assert!(matches!(d, DaemonMsg::B(_))); }";
    assert_eq!(problems_in(code, &[]), NONE_SENT);
}

#[test]
fn a_message_that_only_a_test_builds_has_no_sender() {
    let build = "fn f() { ClientMsg::A { n: 1 }; DaemonMsg::B(1); }";
    for gate in [
        "#[test]",
        "#[tokio::test]",
        "#[cfg(test)]",
        "#[cfg(all(test, unix))]",
        "#[cfg(any(test, feature = \"test-support\"))]",
        "#[cfg(feature = \"test-env\")]",
    ] {
        assert_eq!(problems_in(&format!("{gate} {build}"), &[]), NONE_SENT);
        let method = format!("impl X {{ {gate} {build} }}");
        assert_eq!(problems_in(&method, &[]), NONE_SENT, "{gate}");
        let module = format!("{gate} mod tests {{ {build} }}");
        assert_eq!(problems_in(&module, &[]), NONE_SENT, "{gate}");
    }
    for product in [
        "#[cfg(unix)]",
        "#[cfg(any(windows, test))]",
        "#[cfg(not(test))]",
    ] {
        assert!(problems_in(&format!("{product} {build}"), &[]).is_empty());
    }
}

#[test]
fn a_test_module_in_its_own_file_is_no_product_code() {
    let build = "fn f() { ClientMsg::A { n: 1 }; DaemonMsg::B(1); }";
    for (declaration, file) in [
        ("#[cfg(test)] mod checks;", "x/src/code/checks.rs"),
        (
            "#[cfg(test)] #[path = \"code_t.rs\"] mod checks;",
            "x/src/code_t.rs",
        ),
    ] {
        let files = [("x/src/code.rs", declaration), (file, build)];
        assert_eq!(problems_of(&files, &[]), NONE_SENT, "{file}");
    }
}

#[test]
fn messages_built_inside_macros_count() {
    let select = "async fn f() { tokio::select! { biased; m = rx.recv(), if open => { \
                  tx.send(ClientMsg::A { n: 1 }) } _ = done => tx.send(DaemonMsg::B(1)), \
                  else => break } }";
    assert!(problems_in(select, &[]).is_empty());
    let list = "fn f() { vec![ClientMsg::A { n: 1 }]; debug!(\"{}\", DaemonMsg::B(1)); }";
    assert!(problems_in(list, &[]).is_empty());
}

#[test]
fn a_macro_that_names_a_message_and_cannot_be_read_is_reported() {
    let code = "fn f() {\n odd!(ClientMsg::A => => DaemonMsg::B); odd!(a => => b); }";
    let problems = problems_in(code, &[]);
    assert_eq!(
        problems[0],
        "macro names a message and cannot be read: x/src/code.rs:2"
    );
    assert_eq!(problems[1..], NONE_SENT);
}

#[test]
fn an_allow_list_entry_must_be_needed_known_and_explained() {
    let code = "\nfn f() { DaemonMsg::B(1); }";
    let allowed = |entry| problems_in(code, &[("ClientMsg::A", "why"), entry]);
    assert!(problems_in(code, &[("ClientMsg::A", "why")]).is_empty());
    assert_eq!(
        allowed(("DaemonMsg::B", "why")),
        ["allowed but sent: DaemonMsg::B, x/src/code.rs:2"]
    );
    assert_eq!(
        allowed(("DaemonMsg::Gone", "why")),
        ["allowed but unknown: DaemonMsg::Gone"]
    );
    assert_eq!(
        problems_in(code, &[("ClientMsg::A", " ")]),
        ["allowed without a reason: ClientMsg::A"]
    );
}
