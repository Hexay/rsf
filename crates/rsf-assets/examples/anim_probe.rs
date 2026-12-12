// Throwaway stage-0 probe (research/client/skinning-probe.md). Not committed.
use rsf_assets::catalog;
use rsf_assets::typed::{GameObject, Transform};
use rsf_assets::{Library, Located, Resolver, Value, install};
use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;

const TRANSFORM: i32 = 4;

fn arr<'a, 'v>(v: &'v Value<'a>, p: &str) -> &'v [Value<'a>] {
    v.path(p).and_then(Value::as_array).unwrap_or(&[])
}
fn int(v: &Value<'_>, p: &str) -> i64 {
    v.path(p).and_then(Value::as_i64).unwrap_or(-999)
}
fn flt(v: &Value<'_>, p: &str) -> f64 {
    v.path(p).and_then(Value::as_f64).unwrap_or(f64::NAN)
}
fn name(v: &Value<'_>) -> String {
    v.path("m_Name").and_then(Value::as_str).unwrap_or("?").to_owned()
}
fn tos(v: &Value<'_>) -> BTreeMap<u32, String> {
    match v.get("m_TOS") {
        Some(Value::Map(m)) => m
            .iter()
            .filter_map(|(k, v)| Some((k.parse().ok()?, v.as_str()?.to_owned())))
            .collect(),
        _ => BTreeMap::new(),
    }
}

fn read<'r>(res: &'r Resolver<'_>, at: Located<'_>) -> Value<'r> {
    res.section(at.section)
        .and_then(|s| s.read(at.object))
        .unwrap_or(Value::Map(BTreeMap::new()))
}

#[derive(Default)]
struct ClipSum {
    streamed_words: usize,
    curve_count: i64,
    dense: (i64, i64, f64, usize),
    constant: usize,
    bindings: BTreeMap<(i64, i64), usize>,
    t_attrs: BTreeMap<i64, usize>,
}

fn clip_sum(c: &Value<'_>) -> ClipSum {
    let mc = "m_MuscleClip.m_Clip.data";
    let mut s = ClipSum {
        streamed_words: arr(c, &format!("{mc}.m_StreamedClip.data")).len(),
        curve_count: int(c, &format!("{mc}.m_StreamedClip.curveCount")),
        dense: (
            int(c, &format!("{mc}.m_DenseClip.m_FrameCount")),
            int(c, &format!("{mc}.m_DenseClip.m_CurveCount")),
            flt(c, &format!("{mc}.m_DenseClip.m_SampleRate")),
            arr(c, &format!("{mc}.m_DenseClip.m_SampleArray")).len(),
        ),
        constant: arr(c, &format!("{mc}.m_ConstantClip.data")).len(),
        ..Default::default()
    };
    for b in arr(c, "m_ClipBindingConstant.genericBindings") {
        let t = int(b, "typeID");
        *s.bindings.entry((t, int(b, "customType"))).or_default() += 1;
        if t == TRANSFORM as i64 {
            *s.t_attrs.entry(int(b, "attribute")).or_default() += 1;
        }
    }
    s
}

fn print_clip(c: &Value<'_>) {
    let s = clip_sum(c);
    let legacy: Vec<String> = [
        "m_RotationCurves",
        "m_CompressedRotationCurves",
        "m_EulerCurves",
        "m_PositionCurves",
        "m_ScaleCurves",
        "m_FloatCurves",
        "m_PPtrCurves",
    ]
    .iter()
    .filter(|k| !arr(c, k).is_empty())
    .map(|k| format!("{k}={}", arr(c, k).len()))
    .collect();
    println!(
        "      clip {:?} legacy={} compressed={} rate={} len={:.3}s muscleSize={} streamed={}w/{}curves dense(frames,curves,rate,samples)={:?} const={} bindings(typeID,customType)={:?} transformAttrs={:?} genRoot={} events={} legacyCurves=[{}]",
        name(c),
        int(c, "m_Legacy"),
        int(c, "m_Compressed"),
        flt(c, "m_SampleRate"),
        flt(c, "m_MuscleClip.m_StopTime") - flt(c, "m_MuscleClip.m_StartTime"),
        int(c, "m_MuscleClipSize"),
        s.streamed_words,
        s.curve_count,
        s.dense,
        s.constant,
        s.bindings,
        s.t_attrs,
        int(c, "m_HasGenericRootTransform"),
        arr(c, "m_Events").len(),
        legacy.join(" ")
    );
}

fn print_avatar(a: &Value<'_>) {
    let h = "m_Avatar.m_Human.data";
    let hbi = arr(a, &format!("{h}.m_HumanBoneIndex"));
    let mapped = hbi.iter().filter(|v| v.as_i64().is_some_and(|i| i >= 0)).count();
    println!(
        "    avatar {:?}: skeleton nodes={} human skeleton nodes={} humanBoneIndex mapped={}/{} desc.m_Human={} desc.m_Skeleton={} TOS={} rootMotionBone={} hasTDoF={} scale={}",
        name(a),
        arr(a, "m_Avatar.m_AvatarSkeleton.data.m_Node").len(),
        arr(a, &format!("{h}.m_Skeleton.data.m_Node")).len(),
        mapped,
        hbi.len(),
        arr(a, "m_HumanDescription.m_Human").len(),
        arr(a, "m_HumanDescription.m_Skeleton").len(),
        tos(a).len(),
        int(a, "m_Avatar.m_RootMotionBoneIndex"),
        int(a, &format!("{h}.m_HasTDoF")),
        flt(a, &format!("{h}.m_Scale")),
    );
    let names: Vec<String> = arr(a, "m_HumanDescription.m_Human")
        .iter()
        .take(6)
        .map(|b| {
            format!(
                "{}->{}",
                b.path("m_HumanName").and_then(Value::as_str).unwrap_or(""),
                b.path("m_BoneName").and_then(Value::as_str).unwrap_or("")
            )
        })
        .collect();
    if !names.is_empty() {
        println!("      human map e.g. {names:?}");
    }
}

fn print_controller(res: &Resolver<'_>, at: Located<'_>, max_clips: usize) {
    let c = read(res, at);
    let names = tos(&c);
    let nm = |id: i64| names.get(&(id as u32)).cloned().unwrap_or_else(|| format!("#{id:x}"));
    let layers = arr(&c, "m_Controller.m_LayerArray");
    let sms = arr(&c, "m_Controller.m_StateMachineArray");
    println!(
        "    controller {:?}: layers={} stateMachines={} TOS={}",
        name(&c),
        layers.len(),
        sms.len(),
        names.len()
    );
    for (i, l) in layers.iter().enumerate() {
        let l = l.get("data").unwrap_or(l);
        println!(
            "      layer {i}: sm={} blend={} weight={} bodyMask=({:x},{:x},{:x}) skelMask={} ikPass={}",
            int(l, "m_StateMachineIndex"),
            int(l, "(int&)m_LayerBlendingMode"),
            flt(l, "m_DefaultWeight"),
            int(l, "m_BodyMask.word0"),
            int(l, "m_BodyMask.word1"),
            int(l, "m_BodyMask.word2"),
            arr(l, "m_SkeletonMask.data.m_Data").len(),
            int(l, "m_IKPass"),
        );
    }
    let (mut states, mut trees, mut types) = (0, 0, BTreeMap::<i64, usize>::new());
    for (i, sm) in sms.iter().enumerate() {
        let sm = sm.get("data").unwrap_or(sm);
        let st = arr(sm, "m_StateConstantArray");
        states += st.len();
        let mut sample = Vec::new();
        for s in st {
            let s = s.get("data").unwrap_or(s);
            for bt in arr(s, "m_BlendTreeConstantArray") {
                trees += 1;
                for n in arr(bt, "data.m_NodeArray") {
                    if arr(n, "data.m_ChildIndices").is_empty() {
                        continue;
                    }
                    *types.entry(int(n, "data.m_BlendType")).or_default() += 1;
                }
            }
            if sample.len() < 8 {
                sample.push(nm(int(s, "m_NameID")));
            }
        }
        println!(
            "      sm {i}: states={} anyState={} e.g. {sample:?}",
            st.len(),
            arr(sm, "m_AnyStateTransitionConstantArray").len()
        );
    }
    println!("      total states={states} blendTreeConstants={trees} blendTypes(0=1D,1=2Dsimple,2=2Dfree,3=2Dcart,4=direct)={types:?}");
    let params: Vec<String> = arr(&c, "m_Controller.m_Values.data.m_ValueArray")
        .iter()
        .map(|p| {
            let t = match int(p, "m_Type") {
                1 => "float",
                3 => "int",
                4 => "bool",
                9 => "trigger",
                _ => "?",
            };
            format!("{}:{t}", nm(int(p, "m_ID")))
        })
        .collect();
    println!("      params({})={params:?}", params.len());
    let clips = arr(&c, "m_AnimationClips");
    let uniq: BTreeSet<_> = clips.iter().filter_map(Value::as_asset_ref).collect();
    println!("      clips refs={} unique={}", clips.len(), uniq.len());
    for r in uniq.iter().take(max_clips) {
        if let Ok(Some(cl)) = res.resolve(at.section, *r) {
            print_clip(&read(res, cl));
        }
    }
}

fn print_animator(res: &Resolver<'_>, at: Located<'_>) {
    let a = read(res, at);
    println!(
        "  Animator #{} cull={} update={} rootMotion={} hasHierarchy={}",
        at.object.path_id,
        int(&a, "m_CullingMode"),
        int(&a, "m_UpdateMode"),
        int(&a, "m_ApplyRootMotion"),
        int(&a, "m_HasTransformHierarchy")
    );
    match a.get("m_Avatar").and_then(Value::as_asset_ref) {
        Some(r) => match res.resolve(at.section, r) {
            Ok(Some(av)) => print_avatar(&read(res, av)),
            _ => println!("    avatar unresolved {r:?}"),
        },
        None => println!("    avatar: none"),
    }
    let Some(r) = a.get("m_Controller").and_then(Value::as_asset_ref) else {
        println!("    controller: none");
        return;
    };
    let Ok(Some(ctl)) = res.resolve(at.section, r) else {
        println!("    controller unresolved {r:?}");
        return;
    };
    if ctl.object.class_id == 221 {
        let o = read(res, ctl);
        println!(
            "    override controller {:?}: overrides={}",
            name(&o),
            arr(&o, "m_Clips").len()
        );
        if let Some(b) = o.get("m_Controller").and_then(Value::as_asset_ref)
            && let Ok(Some(base)) = res.resolve(ctl.section, b)
        {
            print_controller(res, base, 4);
        }
    } else {
        print_controller(res, ctl, 4);
    }
}

fn walk(res: &Resolver<'_>, root: Located<'_>) -> Result<(), Box<dyn Error>> {
    let (mut stack, mut smr) = (vec![root], 0);
    while let Some(at) = stack.pop() {
        let go: GameObject = res.typed(at)?;
        for c in &go.components {
            let Some(comp) = res.resolve(at.section, *c)? else { continue };
            match comp.object.class_id {
                95 => {
                    println!(" on {:?}", go.name);
                    print_animator(res, comp);
                }
                137 => {
                    let v = read(res, comp);
                    smr += 1;
                    println!("  SMR {:?} bones={} rootBone={:?}", go.name, arr(&v, "m_Bones").len(), v.get("m_RootBone").and_then(Value::as_asset_ref).map(|r| r.path_id));
                }
                111 => println!("  legacy Animation on {:?}", go.name),
                4 => {
                    let t: Transform = res.typed(comp)?;
                    for k in &t.children {
                        if let Some(kt) = res.resolve(at.section, *k)? {
                            let kt: Transform = res.typed(kt)?;
                            if let Some(g) = res.resolve(at.section, kt.game_object)? {
                                stack.push(g);
                            }
                        }
                    }
                }
                _ => {}
            }
        }
    }
    println!("  SMR total {smr}");
    Ok(())
}

fn census(res: &Resolver<'_>) {
    let (mut n, mut human, mut generic, mut neither) = (0, 0, 0, 0);
    let (mut st, mut de, mut co, mut leg, mut comp, mut only_const) = (0, 0, 0, 0, 0, 0);
    let mut rates: BTreeMap<String, usize> = BTreeMap::new();
    let mut words = 0usize;
    let mut kinds: BTreeMap<(i64, i64), usize> = BTreeMap::new();
    let (mut av_h, mut av_n) = (0, 0);
    for id in res.ids().collect::<Vec<_>>() {
        let Ok(s) = res.section(id) else { continue };
        for o in &s.sf.objects {
            if o.class_id == 90 {
                let Ok(a) = s.read(o) else { continue };
                av_n += 1;
                if !arr(&a, "m_Avatar.m_Human.data.m_Skeleton.data.m_Node").is_empty() {
                    av_h += 1;
                    println!("  humanoid avatar {:?} in {}", name(&a), res.name(id));
                }
            }
            if o.class_id != 74 {
                continue;
            }
            let Ok(c) = s.read(o) else { continue };
            n += 1;
            let cs = clip_sum(&c);
            let h = cs.bindings.keys().any(|(t, _)| *t == 95);
            let g = cs.bindings.keys().any(|(t, _)| *t == TRANSFORM as i64);
            match (h, g) {
                (true, _) => human += 1,
                (false, true) => generic += 1,
                _ => neither += 1,
            }
            for (k, v) in &cs.bindings {
                *kinds.entry(*k).or_default() += v;
            }
            st += (cs.streamed_words > 0) as usize;
            de += (cs.dense.3 > 0) as usize;
            co += (cs.constant > 0) as usize;
            only_const += (cs.streamed_words == 0 && cs.dense.3 == 0) as usize;
            words += cs.streamed_words + cs.dense.3 + cs.constant;
            leg += (int(&c, "m_Legacy") == 1) as usize;
            comp += (int(&c, "m_Compressed") == 1) as usize;
            *rates.entry(format!("{}", flt(&c, "m_SampleRate"))).or_default() += 1;
        }
    }
    println!("\nCENSUS clips={n} humanoid(any typeID 95)={human} generic-only={generic} neither={neither}");
    println!("  streamed>0={st} dense>0={de} constant>0={co} constant-only={only_const} legacy={leg} compressed={comp}");
    println!("  total curve floats/words={words} (~{} MB)", words * 4 / 1_000_000);
    println!("  sample rates={rates:?}");
    println!("  bindings by (typeID,customType)={kinds:?}");
    println!("  avatars={av_n} with human skeleton={av_h}");
}

fn main() -> Result<(), Box<dyn Error>> {
    let dir = install::client_bundles().ok_or("no install")?;
    let lib = Library::open_dir(&dir)?;
    let res = Resolver::new(&lib);
    let cat = catalog::build(&res);
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--census") {
        census(&res);
        return Ok(());
    }
    for pat in &args {
        for (path, at) in cat.entries.iter().filter(|(p, _)| p.contains(pat.as_str())) {
            println!("\n=== {path}");
            if let Err(e) = walk(&res, *at) {
                println!("  error {e}");
            }
        }
    }
    Ok(())
}
