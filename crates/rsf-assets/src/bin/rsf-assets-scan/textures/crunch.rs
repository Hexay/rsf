//! Every crunched Texture2D: `rsf_assets::crunch::unpack` (all levels) -> level 0 decoded with
//! texture2ddecoder's BC decoder, against texture2ddecoder's own crunch -> RGBA (level 0 only).

use super::{Item, items, par};
use rsf_assets::crunch::{self, BlockFormat};
use rsf_assets::serialized::CLASS_TEXTURE2D;
use rsf_assets::{Bundle, Section, typed};
use std::collections::BTreeMap;
use std::error::Error;
use std::time::{Duration, Instant};

#[derive(Default)]
struct Tally {
    textures: u64,
    levels: u64,
    exact: u64,
    mismatched: u64,
    max_diff: u8,
    /// Our unpack failed (the direct decoder may or may not have).
    unpack_errors: u64,
    /// Only the direct decoder failed.
    direct_errors: u64,
    first_problem: Option<String>,
    /// crnlib format id -> count.
    crn_formats: BTreeMap<u32, u64>,
    unpack_time: Duration,
    direct_time: Duration,
}

fn merge(a: &mut Tally, b: Tally) {
    a.textures += b.textures;
    a.levels += b.levels;
    a.exact += b.exact;
    a.mismatched += b.mismatched;
    a.max_diff = a.max_diff.max(b.max_diff);
    a.unpack_errors += b.unpack_errors;
    a.direct_errors += b.direct_errors;
    if a.first_problem.is_none() {
        a.first_problem = b.first_problem;
    }
    for (k, n) in b.crn_formats {
        *a.crn_formats.entry(k).or_default() += n;
    }
    a.unpack_time += b.unpack_time;
    a.direct_time += b.direct_time;
}

fn decode_blocks(
    format: BlockFormat,
    blocks: &[u8],
    w: usize,
    h: usize,
) -> Result<Vec<u32>, &'static str> {
    let mut img = vec![0u32; w * h];
    match format {
        BlockFormat::Bc1 => texture2ddecoder::decode_bc1(blocks, w, h, &mut img),
        BlockFormat::Bc3 => texture2ddecoder::decode_bc3(blocks, w, h, &mut img),
        BlockFormat::Bc4 => texture2ddecoder::decode_bc4(blocks, w, h, &mut img),
        BlockFormat::Bc5 => texture2ddecoder::decode_bc5(blocks, w, h, &mut img),
    }?;
    Ok(img)
}

fn check(item: &Item<'_, '_>, t: &mut Tally) {
    let Ok(tex) = item.section.typed::<typed::Texture2D>(item.object) else {
        return;
    };
    if !tex.format().is_crunched() {
        return;
    }
    t.textures += 1;
    let at = || {
        format!(
            "{} {} ({})",
            item.section.name, item.object.path_id, tex.name
        )
    };
    let data = match tex.data(item.bundle) {
        Ok(d) => d,
        Err(e) => {
            t.unpack_errors += 1;
            t.first_problem
                .get_or_insert_with(|| format!("{}: read: {e}", at()));
            return;
        }
    };
    let start = Instant::now();
    let unpacked = crunch::unpack(&data);
    t.unpack_time += start.elapsed();
    let (info, blocks) = match unpacked {
        Ok(u) => u,
        Err(e) => {
            t.unpack_errors += 1;
            t.first_problem
                .get_or_insert_with(|| format!("{}: unpack: {e}", at()));
            return;
        }
    };
    t.levels += info.levels as u64;
    *t.crn_formats.entry(info.crn_format).or_default() += 1;
    let (w, h) = (tex.width as usize, tex.height as usize);
    let ours = decode_blocks(info.format, &blocks[..info.level_bytes(0)], w, h);
    let start = Instant::now();
    let mut direct = vec![0u32; w * h];
    let direct_ok = texture2ddecoder::decode_unity_crunch(&data, w, h, &mut direct);
    t.direct_time += start.elapsed();
    let ours = match (ours, direct_ok) {
        (Ok(o), Ok(())) => o,
        (Err(e), _) => {
            t.unpack_errors += 1;
            t.first_problem
                .get_or_insert_with(|| format!("{}: bc decode: {e}", at()));
            return;
        }
        (_, Err(e)) => {
            t.direct_errors += 1;
            t.first_problem
                .get_or_insert_with(|| format!("{}: direct: {e}", at()));
            return;
        }
    };
    let diff = ours
        .iter()
        .zip(&direct)
        .map(|(a, b)| channel_diff(*a, *b))
        .max()
        .unwrap_or(0);
    if diff == 0 {
        t.exact += 1;
    } else {
        t.mismatched += 1;
        t.max_diff = t.max_diff.max(diff);
        t.first_problem
            .get_or_insert_with(|| format!("{}: max channel diff {diff}", at()));
    }
}

fn channel_diff(a: u32, b: u32) -> u8 {
    (0..4)
        .map(|i| ((a >> (8 * i)) as u8).abs_diff((b >> (8 * i)) as u8))
        .max()
        .unwrap_or(0)
}

pub fn run(bundles: &[&Bundle], sections: &[(usize, Section<'_>)]) -> Result<(), Box<dyn Error>> {
    let all = items(bundles, sections, CLASS_TEXTURE2D);
    let start = Instant::now();
    let t: Tally = par(&all, check, merge);
    let wall = start.elapsed().as_secs_f64();
    println!(
        "\ncrunch -> BC verify: {} crunched Texture2D, {} levels unpacked, {} exact, {} mismatched \
         (max channel diff {}), {} unpack errors, {} direct-only errors",
        t.textures, t.levels, t.exact, t.mismatched, t.max_diff, t.unpack_errors, t.direct_errors
    );
    println!(
        "  time: {wall:.1}s wall; CPU {:.1}s unpack (all levels), {:.1}s direct (level 0 + BC decode)",
        t.unpack_time.as_secs_f64(),
        t.direct_time.as_secs_f64()
    );
    let formats: Vec<String> = t
        .crn_formats
        .iter()
        .map(|(k, n)| format!("crn{k}: {n}"))
        .collect();
    println!("  crn formats: {}", formats.join(", "));
    if let Some(p) = &t.first_problem {
        println!("  first problem: {p}");
    }
    if t.mismatched + t.unpack_errors + t.direct_errors > 0 {
        return Err("verify-crunch: problems found".into());
    }
    println!("verify-crunch: every crunched texture matched exactly");
    Ok(())
}
