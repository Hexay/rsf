//! Every Texture2D / Cubemap / Texture2DArray by format, with the upload path's verdict.

use super::{Item, items, par};
use rsf_assets::serialized::{CLASS_CUBEMAP, CLASS_TEXTURE2D, CLASS_TEXTURE2DARRAY};
use rsf_assets::upload::{self, Role, Source};
use rsf_assets::{Bundle, Section, typed};
use std::collections::BTreeMap;

#[derive(Default)]
struct Row {
    count: u64,
    srgb: u64,
    /// Width or height not a multiple of 4.
    unaligned: u64,
    inline: u64,
    bytes: u64,
    /// Upload dry-run (non-crunched only): failures, and the first message.
    failed: u64,
    first_failure: Option<String>,
}

type Table = BTreeMap<String, Row>;

fn merge(a: &mut Table, b: Table) {
    for (k, r) in b {
        let o = a.entry(k).or_default();
        o.count += r.count;
        o.srgb += r.srgb;
        o.unaligned += r.unaligned;
        o.inline += r.inline;
        o.bytes += r.bytes;
        o.failed += r.failed;
        if o.first_failure.is_none() {
            o.first_failure = r.first_failure;
        }
    }
}

fn texture(t: &typed::Texture2D<'_>, bundle: &Bundle, class: &str, table: &mut Table) {
    let fmt = t.format();
    let row = table.entry(format!("{class} {}", fmt.label())).or_default();
    row.count += 1;
    row.srgb += t.is_srgb() as u64;
    row.unaligned += (t.width % 4 != 0 || t.height % 4 != 0) as u64;
    row.inline += (!t.stream.is_streamed()) as u64;
    row.bytes += t.complete_image_size as u64;
    if upload::source(fmt) == Some(Source::Crunch) {
        return;
    }
    if let Err(e) = upload::texture2d(t, bundle, Role::Color) {
        row.failed += 1;
        row.first_failure.get_or_insert_with(|| e.to_string());
    }
}

fn visit(item: &Item<'_, '_>, table: &mut Table) {
    let (s, o, b) = (item.section, item.object, item.bundle);
    match o.class_id {
        CLASS_TEXTURE2D => match s.typed::<typed::Texture2D>(o) {
            Ok(t) => texture(&t, b, "Texture2D", table),
            Err(e) => bump_error(table, "Texture2D", e),
        },
        CLASS_CUBEMAP => match s.typed::<typed::Cubemap>(o) {
            Ok(c) => texture(&c.texture, b, "Cubemap", table),
            Err(e) => bump_error(table, "Cubemap", e),
        },
        _ => match s.typed::<typed::Texture2DArray>(o) {
            Ok(a) => {
                let key = format!("Texture2DArray graphics{}", a.graphics_format);
                let row = table.entry(key).or_default();
                row.count += 1;
                row.srgb += (a.color_space == 1) as u64;
                row.inline += (!a.stream.is_streamed()) as u64;
                row.bytes += a.data_size as u64;
                if let Err(e) = upload::texture2d_array(&a, b) {
                    row.failed += 1;
                    row.first_failure.get_or_insert_with(|| e.to_string());
                }
            }
            Err(e) => bump_error(table, "Texture2DArray", e),
        },
    }
}

fn bump_error(table: &mut Table, class: &str, e: typed::Error) {
    let row = table.entry(format!("{class} DECODE ERROR")).or_default();
    row.count += 1;
    row.first_failure.get_or_insert_with(|| e.to_string());
}

pub fn run(bundles: &[&Bundle], sections: &[(usize, Section<'_>)]) {
    let mut all = Vec::new();
    for class in [CLASS_TEXTURE2D, CLASS_CUBEMAP, CLASS_TEXTURE2DARRAY] {
        all.extend(items(bundles, sections, class));
    }
    let table: Table = par(&all, visit, merge);
    println!(
        "{:<36} {:>7} {:>7} {:>9} {:>7} {:>10} {:>8}",
        "class format", "count", "sRGB", "unaligned", "inline", "MB", "upl.fail"
    );
    for (k, r) in &table {
        println!(
            "{k:<36} {:>7} {:>7} {:>9} {:>7} {:>10.1} {:>8}",
            r.count,
            r.srgb,
            r.unaligned,
            r.inline,
            r.bytes as f64 / 1048576.0,
            r.failed
        );
    }
    for (k, r) in &table {
        if let Some(f) = &r.first_failure {
            println!("  first failure, {k}: {f}");
        }
    }
}
