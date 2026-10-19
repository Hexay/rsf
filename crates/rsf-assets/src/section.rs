//! A parsed SerializedFile node together with the bytes its objects index into.

use crate::object::{self, Value};
use crate::serialized::{self, Object, SerializedFile};
use crate::typed;
use crate::unityfs::{Bundle, Node};
use std::borrow::Cow;
use std::io;

pub struct Section<'a> {
    pub name: &'a str,
    /// Borrowed from the mmap for stored bundles.
    pub data: Cow<'a, [u8]>,
    pub sf: SerializedFile,
}

impl<'a> Section<'a> {
    pub fn open<B: AsRef<[u8]>>(bundle: &'a Bundle<B>, node: &'a Node) -> io::Result<Self> {
        let data = bundle.node_bytes(node)?;
        let sf = serialized::read(&data)?;
        Ok(Self {
            name: &node.name,
            data,
            sf,
        })
    }

    /// Every SerializedFile node in the bundle (most bundles have one; scene bundles have
    /// a scene plus `.sharedAssets` per scene).
    pub fn all<B: AsRef<[u8]>>(
        bundle: &'a Bundle<B>,
    ) -> impl Iterator<Item = (&'a Node, io::Result<Self>)> {
        bundle
            .nodes()
            .iter()
            .filter(|n| n.is_serialized())
            .map(|n| (n, Self::open(bundle, n)))
    }

    /// The generic (slow) path: any class, as a `Value` tree driven by its type tree.
    pub fn read(&self, o: &Object) -> io::Result<Value<'_>> {
        object::read(&self.data, &self.sf, o)
    }

    /// The fast path for classes with a hand-written decoder, e.g. `typed::<typed::Mesh>(o)`.
    pub fn typed<'s, T: typed::Decode<'s>>(&'s self, o: &Object) -> Result<T, typed::Error> {
        typed::read(&self.data, &self.sf, o)
    }

    pub fn by_path_id(&self, path_id: i64) -> Option<&Object> {
        self.sf.objects.iter().find(|o| o.path_id == path_id)
    }
}
