//! `rsf-xlate <shader name> [<pass name or index> [KEYWORD,...]]`: lists a shader's passes, or
//! translates one pass variant and prints its interface (nothing but the user cache is written).

use rsf_assets::shader::params::Layout;
use rsf_assets::{Library, Resolver, install};
use rsf_shader_xlate::find::{self, FullShader};
use rsf_shader_xlate::{Stage, Translator};

type Res<T> = Result<T, Box<dyn std::error::Error>>;

fn print_stage(label: &str, layout: &Layout, stage: &Stage) {
    println!("{label}: {} resources, wgsl {}", stage.resources.len(), match &stage.wgsl {
        Ok(t) => format!("ok ({} lines)", t.lines().count()),
        Err(e) => format!("FAILED: {}", e.lines().next().unwrap_or("")),
    });
    for r in &stage.resources {
        println!("  reg {:3} binding {:3} {:?}", r.register, r.binding, r.kind);
    }
    for cb in layout.cbuffers.iter().filter(|c| c.slot >= 0) {
        println!("  cb{} {} ({} bytes)", cb.slot, cb.name, cb.size);
        for f in &cb.fields {
            println!("    {:4} {} {}x{} [{}] {:?}", f.offset, f.name, f.rows, f.cols, f.array, f.ty);
        }
    }
    for t in &layout.textures {
        println!("  t{} s{} dim {} {}", t.slot, t.sampler, t.dim, t.name);
    }
    for (id, reg) in &layout.samplers {
        println!("  s{reg} inline sampler {id}");
    }
    println!("  in {:?}\n  out {:?}", stage.inputs, stage.outputs);
}

fn run() -> Res<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let name = args.first().ok_or("usage: rsf-xlate <shader> [<pass> [KEYWORD,...]]")?;
    let dir = install::client_bundles().ok_or("no Rust client install found")?;
    let lib = Library::open_dir(&dir)?;
    let res = Resolver::new(&lib);
    let files = find::loose_files()?;
    let sh: FullShader<'_> = match find::loose_named(&res, &files, &[name]) {
        Ok(mut v) => v.remove(0),
        Err(_) => find::bundle_shader(&res, name)?,
    };
    let Some(pass) = args.get(1) else {
        for p in &sh.meta.props {
            println!("prop {} {:?} default {:?}", p.name, p.kind, p.default);
        }
        for (si, s) in sh.meta.sub_shaders.iter().enumerate() {
            for (pi, p) in s.passes.iter().enumerate() {
                println!("{si}/{pi} {:?} {:?}", p.name, p.tags);
            }
        }
        return Ok(());
    };
    let at = match pass.parse::<usize>() {
        Ok(i) => (0, i),
        Err(_) => find::find_pass(&sh.meta, pass).ok_or("no such pass")?,
    };
    let keywords: Vec<&str> =
        args.get(2).map(|k| k.split(',').filter(|k| !k.is_empty()).collect()).unwrap_or_default();
    let blobs = find::pass_blobs(&sh.full, at, &keywords)?;
    let xl = Translator::default();
    for (label, b, group) in [("vs", &blobs.vs, 0), ("ps", &blobs.ps, 1)] {
        println!("{label} variant {} keywords {:?} exact {}", b.selection.index, b.selection.program.keywords, b.selection.exact);
        print_stage(label, &b.layout, &xl.stage(&b.dxbc, group)?);
    }
    Ok(())
}

fn main() {
    if let Err(e) = run() {
        eprintln!("rsf-xlate: {e}");
        std::process::exit(1);
    }
}
