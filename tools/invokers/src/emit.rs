//! The generated source: one invoker per callable port, one decoder per struct they take, and a
//! table holding every port, the blocked ones with their reason.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use syn::{Attribute, Expr, ExprLit, Fields, Lit, Meta};

use crate::index::Def;
use crate::ports::{By, Param, Port};
use crate::types::{Ty, Types, short};

/// Vanilla's name for a field from its doc line, when the line starts with one: "`lastDismountTime`."
fn doc_alias(attrs: &[Attribute]) -> Option<String> {
    let first = attrs.iter().find_map(|a| {
        let Meta::NameValue(nv) = &a.meta else { return None };
        let Expr::Lit(ExprLit { lit: Lit::Str(s), .. }) = &nv.value else { return None };
        Some(s.value())
    })?;
    let name = first.trim_start().strip_prefix('`')?.split('`').next()?.to_owned();
    let ok = name.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '.') && name.starts_with(|c: char| c.is_alphabetic() || c == '_');
    ok.then(|| name.rsplit('.').next().unwrap_or(&name).to_owned())
}

/// Every struct and enum a type holds.
fn parts(t: &Ty, out: &mut BTreeSet<(bool, String)>) {
    match t {
        Ty::Opt(e) | Ty::List(e) | Ty::Array(e, _) => parts(e, out),
        Ty::Struct(d) => _ = out.insert((true, d.clone())),
        Ty::Enum(d) => _ = out.insert((false, d.clone())),
        _ => {}
    }
}

/// `Option` over a value type: vanilla's field is never null, so what None stands for is ours' own.
fn own_none(t: &Ty) -> bool {
    matches!(t, Ty::Opt(e) if !matches!(&**e, Ty::Leaf(l) if l == "u64" || l == "String") && !matches!(**e, Ty::List(_)))
}

pub struct Emit<'a> {
    pub types: &'a Types<'a>,
    queue: BTreeSet<(bool, String)>,
    done: BTreeSet<String>,
    out: String,
}

impl<'a> Emit<'a> {
    pub fn new(types: &'a Types<'a>) -> Self {
        Self { types, queue: BTreeSet::new(), done: BTreeSet::new(), out: String::new() }
    }

    fn need(p: &Param) -> String {
        match &p.reads {
            None => "ALL".to_owned(),
            Some(f) => format!("Need::Only(&[{}])", f.iter().map(|f| format!("{f:?}")).collect::<Vec<_>>().join(", ")),
        }
    }

    /// An invoker's body, or why its types stop it.
    fn invoker(&mut self, p: &Port) -> Result<String, String> {
        let (mut s, mut args, mut puts) = (String::new(), Vec::new(), String::new());
        for (i, a) in p.params.iter().enumerate() {
            let code = self.types.code(&a.ty).ok_or("no-decoder: array length")?;
            parts(&a.ty, &mut self.queue);
            let m = if a.by == By::Mut { "mut " } else { "" };
            _ = writeln!(s, "    let (a{i}, {m}v{i}) = cx.param::<{code}>({:?}, {})?;", crate::camel(&a.name), Self::need(a));
            args.push(match a.by {
                By::Value => format!("v{i}"),
                By::Ref => format!("&v{i}"),
                By::Mut => format!("&mut v{i}"),
            });
            if a.by == By::Mut {
                _ = writeln!(puts, "    cx.put(&a{i}, &v{i}, {})?;", Self::need(a));
            }
        }
        let call = format!("{}({})", p.callee, args.join(", "));
        match &p.ret {
            Some(t) => match self.types.code(t) {
                Some(code) => {
                    parts(t, &mut self.queue);
                    _ = writeln!(s, "    cx.ret::<{code}>(&{call})?;\n{puts}");
                }
                None => {
                    let why = if let Ty::Bad(w) | Ty::BadDefault(w) = t { w.replacen("no-decoder", "no-encoder", 1) } else { "no-encoder: ?".into() };
                    _ = writeln!(s, "    cx.no_ret({why:?})?;\n    let _ = {call};\n{puts}");
                }
            },
            None => _ = writeln!(s, "    {call};\n{puts}"),
        }
        Ok(s)
    }

    fn fields(&self, def: &str) -> Vec<(String, Ty, Option<String>)> {
        let Some(Def::Struct(d)) = self.types.ix.defs.get(def) else { return Vec::new() };
        let Fields::Named(f) = &d.fields else { return Vec::new() };
        let home = def.rsplit_once("::").map_or("", |x| x.0);
        f.named
            .iter()
            .map(|f| (f.ident.as_ref().map(ToString::to_string).unwrap_or_default(), self.types.of(home, &f.ty), doc_alias(&f.attrs)))
            .collect()
    }

    fn decoder(&mut self, def: &str) {
        let path = self.types.ix.public(def).unwrap_or(def).to_owned();
        let (mut dec, mut put) = (String::new(), String::new());
        for (n, t, alias) in self.fields(def) {
            let at = format!("at, {n:?}, {alias:?}, Self::NAME, need");
            let unread = if self.types.has_default(&t) { "Some(Default::default)" } else { "None" };
            let gap = match &t {
                Ty::Bad(w) | Ty::BadDefault(w) => Some(w.clone()),
                t if own_none(t) => Some(format!("unmapped: {}.{n} | what None stands for", short(def))),
                _ => None,
            };
            match gap {
                Some(w) => _ = writeln!(dec, "            {n}: cx.gap({at}, {unread}, {w:?})?,"),
                None => {
                    parts(&t, &mut self.queue);
                    _ = writeln!(dec, "            {n}: cx.field({at}, {unread})?,");
                    _ = writeln!(put, "        cx.put_field({at}, &self.{n}, out)?;");
                }
            }
        }
        _ = writeln!(
            self.out,
            "impl Dec for {path} {{\n    const NAME: &'static str = {:?};\n    const STRUCT: bool = true;\n    fn dec(cx: &Cx, at: &At, need: Need) -> Result<Self, String> {{\n        Ok(Self {{\n{dec}        }})\n    }}\n    fn put(&self, cx: &Cx, at: &At, need: Need, out: &mut Out) -> Result<(), String> {{\n{put}        Ok(())\n    }}\n}}",
            short(def)
        );
    }

    fn enum_(&mut self, def: &str) {
        let Some(Def::Enum(e)) = self.types.ix.defs.get(def) else { return };
        let path = self.types.ix.public(def).unwrap_or(def);
        let arms: String = e
            .variants
            .iter()
            .filter_map(|v| Some((&v.ident, quote::ToTokens::to_token_stream(&v.discriminant.as_ref()?.1).to_string().replace(' ', ""))))
            .fold(String::new(), |s, (v, d)| s + &format!("            {d} => Self::{v},\n"));
        let back: String = e
            .variants
            .iter()
            .filter_map(|v| Some((&v.ident, quote::ToTokens::to_token_stream(&v.discriminant.as_ref()?.1).to_string().replace(' ', ""))))
            .fold(String::new(), |s, (v, d)| s + &format!("            Self::{v} => {d},\n"));
        let name = short(def);
        _ = writeln!(
            self.out,
            "impl Dec for {path} {{\n    const NAME: &'static str = {name:?};\n    fn dec(cx: &Cx, at: &At, need: Need) -> Result<Self, String> {{\n        Ok(match i64::dec(cx, at, need)? {{\n{arms}            n => return Err(format!(\"no-decoder: {name} | value {{n}}\")),\n        }})\n    }}\n    fn put(&self, cx: &Cx, at: &At, need: Need, out: &mut Out) -> Result<(), String> {{\n        let n: i64 = match self {{\n{back}        }};\n        n.put(cx, at, need, out)\n    }}\n}}"
        );
    }

    /// The whole file for one crate's ports.
    pub fn file(mut self, ports: &[Port]) -> String {
        let mut rows = String::new();
        for (k, p) in ports.iter().enumerate() {
            let body = match &p.blocked {
                Some(w) => Err(w.clone()),
                None => self.invoker(p),
            };
            let call = match body {
                Ok(b) => {
                    _ = writeln!(self.out, "fn i{k}(cx: &mut Cx) -> Result<(), String> {{\n{b}    Ok(())\n}}");
                    format!("Ok(i{k})")
                }
                Err(w) => format!("Err({w:?})"),
            };
            let names: Vec<String> = p.params.iter().map(|a| format!("{:?}", crate::camel(&a.name))).collect();
            for t in &p.tags {
                _ = writeln!(rows, "    Invoker {{ tag: {t:?}, site: {:?}, params: &[{}], call: {call} }},", p.site, names.join(", "));
            }
        }
        while let Some((st, d)) = self.queue.pop_first() {
            if self.done.insert(d.clone()) {
                if st { self.decoder(&d) } else { self.enum_(&d) }
            }
        }
        format!("// @generated by tools/invokers. Never edit.\nuse crate::run::*;\n\npub static INVOKERS: &[Invoker] = &[\n{rows}];\n\n{}", self.out)
    }
}

/// Blocked ports by reason key, most first.
pub fn blocked(ports: &[Port]) -> Vec<(String, usize)> {
    let mut by: BTreeMap<String, usize> = BTreeMap::new();
    for w in ports.iter().filter_map(|p| p.blocked.as_ref()) {
        *by.entry(w.split(" | ").next().unwrap_or(w).to_owned()).or_default() += 1;
    }
    let mut v: Vec<_> = by.into_iter().collect();
    v.sort_by_key(|(w, n)| (std::cmp::Reverse(*n), w.clone()));
    v
}
