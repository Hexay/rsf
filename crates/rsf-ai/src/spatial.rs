//! Facepunch's `Spatial.Grid<T>` (generic: rsre's census skips it, so no `/// port:` tags): square
//! cells over a centred world, each a .NET `HashSet<T>` (enumeration = slot order, freed slots reused).

use rsf_nav::dict::Dict;

pub struct Grid<T> {
    cell_size: i32,
    cell_count: i32,
    center_x: f32,
    center_y: f32,
    /// Empty until the first add (a fresh grid is a `Default` stand-in on every brain pass:
    /// allocating its 64k nodes up front cost half a live-wolf replay).
    nodes: Vec<Option<Dict<T, ()>>>,
    /// `Lookup`: the object's node index.
    lookup: Dict<T, usize>,
}

impl<T: PartialEq + Clone> Grid<T> {
    /// `Grid(CellSize = 32, WorldSize = 8096)`.
    pub fn new(cell_size: i32, world_size: f32) -> Self {
        let cell_count = rsf_unity::cast::f32_i32((f64::from(world_size) / f64::from(cell_size as f32) + 0.5) as f32);
        Self { cell_size, cell_count, center_x: world_size * 0.5, center_y: world_size * 0.5, nodes: Vec::new(), lookup: Dict::default() }
    }

    fn clamp(&self, input: f32) -> i32 {
        rsf_unity::cast::MonoClamp::mono_clamp(rsf_unity::cast::f32_i32(input), 0, self.cell_count - 1)
    }

    fn cell(&self, v: f32, center: f32, offset: f32) -> i32 {
        self.clamp(((f64::from(v) + f64::from(center) + f64::from(offset)) / f64::from(self.cell_size as f32)) as f32)
    }

    fn index(&self, i: i32, j: i32) -> usize {
        (i * self.cell_count + j) as usize
    }

    /// `GetNode(x, y, create: true)`.
    fn node(&mut self, x: f32, y: f32) -> usize {
        let x = x + self.center_x;
        let y = y + self.center_y;
        let s = self.cell_size as f32;
        self.index(self.clamp(x / s), self.clamp(y / s))
    }

    fn node_add(&mut self, k: usize, obj: T) {
        if self.nodes.is_empty() {
            self.nodes.resize_with((self.cell_count.max(0) as usize).pow(2), || None);
        }
        self.nodes[k].get_or_insert_with(Dict::default).try_add(obj, ());
    }

    /// `Add`. Gotcha: vanilla's `Lookup.Add` throws on a duplicate after the node took it.
    pub fn add(&mut self, obj: T, x: f32, y: f32) {
        let k = self.node(x, y);
        self.node_add(k, obj.clone());
        self.lookup.try_add(obj, k);
    }

    pub fn contains(&self, obj: &T) -> bool {
        self.lookup.get(obj).is_some()
    }

    /// `Move`: only an object already in the grid.
    pub fn move_to(&mut self, obj: &T, x: f32, y: f32) {
        let k = self.node(x, y);
        let Some(&old) = self.lookup.get(obj) else { return };
        if old != k {
            if let Some(n) = self.nodes[old].as_mut() {
                n.remove(obj);
            }
            self.node_add(k, obj.clone());
            if let Some(v) = self.lookup.get_mut(obj) {
                *v = k;
            }
        }
    }

    pub fn remove(&mut self, obj: &T) -> bool {
        let Some(k) = self.lookup.remove(obj) else { return false };
        if let Some(n) = self.nodes[k].as_mut() {
            n.remove(obj);
        }
        true
    }

    /// `Query(x, y, radius, List<T>)`: whole cells, x-major then y.
    pub fn query(&self, x: f32, y: f32, radius: f32, result: &mut Vec<T>) {
        let (x0, x1) = (self.cell(x, self.center_x, -radius), self.cell(x, self.center_x, radius));
        let (y0, y1) = (self.cell(y, self.center_y, -radius), self.cell(y, self.center_y, radius));
        for i in x0..=x1 {
            for j in y0..=y1 {
                if let Some(Some(n)) = self.nodes.get(self.index(i, j)) {
                    result.extend(n.iter().map(|(t, _)| t.clone()));
                }
            }
        }
    }
}
