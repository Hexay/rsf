//! Cross-file PPtr resolution. A [`Library`] maps every bundle of an install once; a [`Resolver`]
//! indexes every SerializedFile node by its CAB name and follows `fileID` through the file's
//! externals (`archive:/CAB-x/CAB-x`) to the section holding the object. Sections are parsed
//! lazily, on first touch, so opening the whole 50 GB client costs only the bundle directories.

use crate::install;
use crate::object::AssetRef;
use crate::reader::bad;
use crate::section::Section;
use crate::serialized::Object;
use crate::typed;
use crate::unityfs::{Bundle, Node};
use memmap2::Mmap;
use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

pub struct Library<B: AsRef<[u8]> = Mmap> {
    bundles: Vec<(PathBuf, Bundle<B>)>,
}

impl Library<Mmap> {
    /// Maps every `*.bundle` under `dir` (a client `Bundles` directory).
    pub fn open_dir(dir: &Path) -> io::Result<Self> {
        Self::open_files(&install::bundles_under(dir)?)
    }

    /// Maps `paths`, keeping their order (which is [`Resolver::ids`]' order).
    pub fn open_files(paths: &[PathBuf]) -> io::Result<Self> {
        let mut bundles = Vec::with_capacity(paths.len());
        for path in paths {
            let b = Bundle::open(path)
                .map_err(|e| io::Error::new(e.kind(), format!("{}: {e}", path.display())))?;
            bundles.push((path.clone(), b));
        }
        Ok(Self { bundles })
    }
}

impl<B: AsRef<[u8]>> Library<B> {
    pub fn from_bundles(bundles: Vec<(PathBuf, Bundle<B>)>) -> Self {
        Self { bundles }
    }

    pub fn bundles(&self) -> &[(PathBuf, Bundle<B>)] {
        &self.bundles
    }
}

/// One SerializedFile node of a [`Library`], by position in [`Resolver`]'s table.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SectionId(usize);

/// An object found through a [`Resolver`].
#[derive(Clone, Copy)]
pub struct Located<'r> {
    pub section: SectionId,
    pub object: &'r Object,
}

/// A parsed section plus its path id -> object index.
struct Loaded<'a> {
    section: Section<'a>,
    by_path: HashMap<i64, usize>,
}

struct Slot<'a, B: AsRef<[u8]>> {
    bundle: &'a Bundle<B>,
    node: &'a Node,
    loaded: OnceLock<Result<Loaded<'a>, String>>,
}

pub struct Resolver<'a, B: AsRef<[u8]> = Mmap> {
    slots: Vec<Slot<'a, B>>,
    by_cab: HashMap<String, SectionId>,
}

/// `archive:/CAB-x/CAB-x` -> `cab-x`; `None` for built-in resources and other non-archive paths.
pub fn cab_key(external: &str) -> Option<String> {
    let rest = external.strip_prefix("archive:/")?;
    let name = rest.rsplit('/').next().filter(|n| !n.is_empty())?;
    Some(name.to_ascii_lowercase())
}

impl<'a, B: AsRef<[u8]>> Resolver<'a, B> {
    pub fn new(lib: &'a Library<B>) -> Self {
        let mut slots = Vec::new();
        let mut by_cab = HashMap::new();
        for (_, bundle) in &lib.bundles {
            for node in bundle.nodes().iter().filter(|n| n.is_serialized()) {
                by_cab.insert(node.name.to_ascii_lowercase(), SectionId(slots.len()));
                slots.push(Slot {
                    bundle,
                    node,
                    loaded: OnceLock::new(),
                });
            }
        }
        Self { slots, by_cab }
    }

    pub fn ids(&self) -> impl Iterator<Item = SectionId> + use<'a, B> {
        (0..self.slots.len()).map(SectionId)
    }

    /// The section a CAB name (node name, case-insensitive) names.
    pub fn cab(&self, name: &str) -> Option<SectionId> {
        self.by_cab.get(&name.to_ascii_lowercase()).copied()
    }

    pub fn name(&self, id: SectionId) -> &'a str {
        &self.slots[id.0].node.name
    }

    /// The bundle holding the section; `.resS` streams resolve against it.
    pub fn bundle(&self, id: SectionId) -> &'a Bundle<B> {
        self.slots[id.0].bundle
    }

    fn loaded(&self, id: SectionId) -> io::Result<&Loaded<'a>> {
        let slot = &self.slots[id.0];
        let res = slot.loaded.get_or_init(|| {
            let section = Section::open(slot.bundle, slot.node)
                .map_err(|e| format!("{}: {e}", slot.node.name))?;
            let by_path = section
                .sf
                .objects
                .iter()
                .enumerate()
                .map(|(i, o)| (o.path_id, i))
                .collect();
            Ok(Loaded { section, by_path })
        });
        res.as_ref().map_err(|e| bad(e.clone()))
    }

    /// Parses the section on first call.
    pub fn section(&self, id: SectionId) -> io::Result<&Section<'a>> {
        Ok(&self.loaded(id)?.section)
    }

    pub fn object(&self, id: SectionId, path_id: i64) -> io::Result<Option<&Object>> {
        let l = self.loaded(id)?;
        Ok(l.by_path.get(&path_id).map(|&i| &l.section.sf.objects[i]))
    }

    /// Follows `r`, read from an object in `from`. `None` for null refs, externals outside the
    /// library (built-in resources) and missing objects.
    pub fn resolve(&self, from: SectionId, r: AssetRef) -> io::Result<Option<Located<'_>>> {
        if r.is_null() {
            return Ok(None);
        }
        let target = match r.file_id {
            0 => Some(from),
            n if n > 0 => {
                let sf = &self.section(from)?.sf;
                sf.externals
                    .get(n as usize - 1)
                    .and_then(|e| cab_key(e))
                    .and_then(|k| self.by_cab.get(&k).copied())
            }
            _ => None,
        };
        let Some(section) = target else {
            return Ok(None);
        };
        Ok(self
            .object(section, r.path_id)?
            .map(|object| Located { section, object }))
    }

    /// The path id `r` names in Unity's built-in resources (`builtin::File`), when its file is that one.
    pub fn builtin(&self, from: SectionId, r: AssetRef) -> io::Result<Option<i64>> {
        if r.file_id <= 0 || r.path_id == 0 {
            return Ok(None);
        }
        let sf = &self.section(from)?.sf;
        let external = sf.externals.get(r.file_id as usize - 1);
        Ok(external.filter(|e| e.eq_ignore_ascii_case(crate::builtin::EXTERNAL)).map(|_| r.path_id))
    }

    /// Decodes a located object with a typed reader.
    pub fn typed<'s, T: typed::Decode<'s>>(&'s self, at: Located<'_>) -> Result<T, typed::Error> {
        self.section(at.section)?.typed(at.object)
    }
}
