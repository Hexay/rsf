//! What the bench can do with a Rust type: decode it from a vector, default it when no read reaches
//! it, or name what is missing (the `no-invoker` / `no-decoder` keys of rsf-vectors' reasons).

use std::collections::HashSet;

use quote::ToTokens;
use syn::{Expr, Fields, GenericArgument, Item, PathArguments, Type};

use crate::index::{Def, Index};
use crate::tree::is_pub;

#[derive(Debug, Clone, PartialEq)]
pub enum Ty {
    /// A number, bool or string.
    Leaf(String),
    Opt(Box<Ty>),
    /// `Vec<T>`.
    List(Box<Ty>),
    Array(Box<Ty>, String),
    /// A definition of an indexed crate with named fields.
    Struct(String),
    /// A fieldless enum with explicit discriminants.
    Enum(String),
    /// No decoder: the reason.
    Bad(String),
    /// No decoder, but `Default` (a std collection).
    BadDefault(String),
}

const LEAVES: &[&str] = &["bool", "f32", "f64", "i8", "i16", "i32", "i64", "u8", "u16", "u32", "u64", "usize", "String"];
const LISTS: &[&str] = &["rsf_physics::Vec3", "rsf_physics::Quat"];
const EMPTY:&[&str] = &["HashMap", "BTreeMap", "HashSet", "BTreeSet", "VecDeque", "FxHashMap", "FxHashSet"];

/// `rsf_ai::agent::props::Agent` → `rsf_ai::Agent`, the reasons' spelling.
pub fn short(def: &str) -> String {
    match (def.split_once("::"), def.rsplit_once("::")) {
        (Some((c, _)), Some((_, n))) => format!("{c}::{n}"),
        _ => def.to_owned(),
    }
}

pub struct Types<'a> {
    pub ix: &'a Index,
    /// Definitions with a derived or written `Default`.
    defaults: HashSet<String>,
}

fn segs(p: &syn::Path) -> Vec<String> {
    p.segments.iter().map(|s| s.ident.to_string()).collect()
}

impl<'a> Types<'a> {
    pub fn new(ix: &'a Index) -> Self {
        let mut defaults = HashSet::new();
        for (d, def) in &ix.defs {
            let attrs = match def {
                Def::Struct(s) => &s.attrs,
                Def::Enum(e) => &e.attrs,
                _ => continue,
            };
            if attrs.iter().any(|a| a.path().is_ident("derive") && a.to_token_stream().to_string().contains("Default")) {
                defaults.insert(d.clone());
            }
        }
        for (at, m) in &ix.modules {
            for it in &m.items {
                if let Item::Impl(i) = it
                    && i.trait_.as_ref().is_some_and(|t| t.1.is_ident("Default"))
                    && let Type::Path(p) = &*i.self_ty
                {
                    defaults.insert(ix.resolve(at, &segs(&p.path)));
                }
            }
        }
        Self { ix, defaults }
    }

    pub fn of(&self, at: &str, t: &Type) -> Ty {
        self.with(at, t, 0)
    }

    fn with(&self, at: &str, t: &Type, depth: usize) -> Ty {
        let bad = || Ty::Bad(format!("no-decoder: {}", t.to_token_stream().to_string().replace(' ', "")));
        if depth > 8 {
            return bad();
        }
        match t {
            Type::Paren(p) => self.with(at, &p.elem, depth + 1),
            Type::Group(p) => self.with(at, &p.elem, depth + 1),
            Type::Array(a) => match self.with(at, &a.elem, depth + 1) {
                Ty::Bad(w) => Ty::Bad(w),
                Ty::BadDefault(w) => Ty::Bad(w),
                e => Ty::Array(Box::new(e), a.len.to_token_stream().to_string()),
            },
            Type::Path(p) if p.qself.is_none() => {
                let names = segs(&p.path);
                let last = names.last().cloned().unwrap_or_default();
                if names.len() == 1 && LEAVES.contains(&last.as_str()) {
                    return Ty::Leaf(last);
                }
                let args: Vec<&Type> = match p.path.segments.last().map(|s| &s.arguments) {
                    Some(PathArguments::AngleBracketed(a)) => {
                        a.args.iter().filter_map(|g| if let GenericArgument::Type(t) = g { Some(t) } else { None }).collect()
                    }
                    _ => Vec::new(),
                };
                match (last.as_str(), args.as_slice()) {
                    ("Option", [e]) => match self.with(at, e, depth + 1) {
                        Ty::Bad(w) | Ty::BadDefault(w) => Ty::BadDefault(w),
                        e => Ty::Opt(Box::new(e)),
                    },
                    ("Vec", [e]) => match self.with(at, e, depth + 1) {
                        Ty::Bad(w) | Ty::BadDefault(w) => Ty::BadDefault(w),
                        e => Ty::List(Box::new(e)),
                    },
                    (n, _) if EMPTY.contains(&n) => Ty::BadDefault(format!("no-decoder: {n}")),
                    _ => self.named(at, &names, depth),
                }
            }
            _ => bad(),
        }
    }

    fn named(&self, at: &str, names: &[String], depth: usize) -> Ty {
        let def = self.ix.resolve(at, names);
        let bad = |w: &str| if self.defaults.contains(&def) { Ty::BadDefault(w.to_owned()) } else { Ty::Bad(w.to_owned()) };
        match self.ix.defs.get(&def) {
            Some(Def::Alias(a)) if a.generics.params.is_empty() => {
                let home = def.rsplit_once("::").map_or(at, |(m, _)| m);
                self.with(home, &a.ty, depth + 1)
            }
            Some(Def::Struct(_) | Def::Enum(_)) if self.ix.public(&def).is_none() => bad(&format!("no-invoker: private type {}", short(&def))),
            // recorded as a list of its components (rsf-invoke's dec.rs)
            Some(Def::Struct(_)) if LISTS.contains(&short(&def).as_str()) => Ty::Leaf(self.ix.public(&def).unwrap_or(&def).to_owned()),
            Some(Def::Struct(s)) => match &s.fields {
                _ if !s.generics.params.is_empty() => bad(&format!("no-decoder: {} | generic", short(&def))),
                Fields::Named(f) if f.named.iter().any(|f| !is_pub(&f.vis)) => bad(&format!("no-decoder: {} | private fields", short(&def))),
                Fields::Named(_) => Ty::Struct(def),
                _ => bad(&format!("no-decoder: {} | tuple struct", short(&def))),
            },
            // vanilla records an enum as its int: without explicit values ours' order would be a guess
            Some(Def::Enum(e)) => {
                let plain = e.variants.iter().all(|v| matches!(v.fields, Fields::Unit) && v.discriminant.as_ref().is_some_and(|(_, d)| matches!(d, Expr::Lit(_) | Expr::Unary(_))));
                if plain { Ty::Enum(def) } else { bad(&format!("no-decoder: {} | enum without vanilla's values", short(&def))) }
            }
            _ => Ty::Bad(format!("no-decoder: {}", if def.contains("::") { short(&def) } else { def })),
        }
    }

    /// Rust's `Default::default()` compiles for it.
    pub fn has_default(&self, t: &Ty) -> bool {
        match t {
            Ty::Leaf(_) | Ty::Opt(_) | Ty::List(_) | Ty::BadDefault(_) => true,
            Ty::Array(e, n) => n.parse::<usize>().is_ok_and(|n| n <= 32) && self.has_default(e),
            Ty::Struct(d) | Ty::Enum(d) => self.defaults.contains(d),
            Ty::Bad(_) => false,
        }
    }

    /// How another crate writes it.
    pub fn code(&self, t: &Ty) -> Option<String> {
        Some(match t {
            Ty::Leaf(s) => s.clone(),
            Ty::Opt(e) => format!("Option<{}>", self.code(e)?),
            Ty::List(e) => format!("Vec<{}>", self.code(e)?),
            Ty::Array(e, n) => format!("[{}; {}]", self.code(e)?, n.parse::<usize>().ok()?),
            Ty::Struct(d) | Ty::Enum(d) => self.ix.public(d)?.to_owned(),
            Ty::Bad(_) | Ty::BadDefault(_) => return None,
        })
    }
}
