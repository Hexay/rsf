//! A sculpture's collision mesh (`MarchingCubesGenerator.ScheduleMarchChain` on a server): the voxels halved
//! `MarchingCubesManager.ColliderMipLevel` times, then marched.
//! TODO(exact): Burst compiles these jobs with `FloatMode.Fast`; the vertices' last bits were never compared with vanilla's.

use crate::sculpt::{ISO, clear_boundaries};

/// The triangles of each corner mask as hex digits, one an edge: the public-domain table of Cory Bloyd and Paul Bourke
/// ("Polygonising a scalar field"), the winding and order vanilla marches with.
const TRIANGLES: &str = "\
,083,019,183981,12a,08312a,92a029,2832a8a98,3b2,0b28b0,19023b,1b219b98b,3a1ba3,0a108a8ba,3903b9ba9,98aa8b,\
478,430734,019847,419471731,12a847,34730412a,92a902847,2a9297273794,8473b2,b47b24204,90184723b,47b94b9b2921,\
3a13ba784,1ba14b1047b4,47890b9bab03,47b4b99ba,954,954083,054150,854835315,12a954,30812a495,52a542402,2a5325354348,\
95423b,0b208b495,05401523b,21525828b485,a3ba13954,4950818a18ba,54050b5bab03,54858aa8b,978579,930953573,078017157,\
153357,978957a12,a12950530573,802825857a52,2a5253357,7957893b2,95797292027b,23b018178157,b21b17715,958857a13a3b,\
5705097b010aba0,ba0b03a50807570,ba57b5,a65,0835a6,9015a6,1831985a6,165261,165126308,965906026,598582526328,\
23ba65,b08b20a65,01923b5a6,5a61929b298b,63b653513,08b0b50515b6,3b6036065059,65969bb98,5a6478,43047365a,\
1905a6847,a65197173794,612651478,125526304347,847905065026,739794329596269,3b2784a65,5a647242027b,01947823b5a6,\
9219b294b7b45a6,8473b53515b6,51b5b610b7b404b,059065036b63847,65969b4797b9,a4964a,4a649a083,a01a60640,83181686461a,\
149124264,308129249264,024426,832824426,a49a64b23,08228b49a4a6,3b201606461a,64161a48121b8b1,964936913b63,\
8b1810b61914641,3b6360064,648b68,7a678a89a,0730a709a67a,a671a7178180,a67a71173,126168189867,269291679093739,\
780706602,732672,23ba68a89867,20727b09767a9a7,1801781a767a23b,b21b17a61671,896867916b63136,091b67,7807063b0b60,7b6,\
76b,308b76,019b76,819831b76,a126b7,12a3086b7,2902a96b7,6b72a3a83a98,723627,708760620,276237019,162186198876,\
a76a17137,a7617a187108,03707a0a96a7,76a7a88a9,684b86,36b306046,86b846901,946963931b36,6846b82a1,12a30b06b046,\
4b846b0292a9,a93a32943b36463,823842462,042462,190234246438,194142246,8138618466a1,a10a06604,4634386a3039a93,\
a946a4,49576b,083495b76,50154076b,b76834354315,954a1276b,6b712a083495,76b54a42a402,348354325a52b76,723762549,\
954086062687,362376150540,628687218485158,954a16176137,16a176107870954,40a4a503a6a737a,76a7a854a48a,6956b9b89,\
36b063056095,0b805b01556b,6b3635531,12a95b9b8b56,0b306b09656912a,b85b56805a52025,6b36352a3a53,589528562382,\
956960062,158180568382628,156216,13616a386569896,a10a06950560,03856a,a56,b5a75b,b5ab75830,5b75ab190,a75ab7981831,\
b12b71751,08312717572b,9759279022b7,75272b592328982,25a235375,820852875a25,9015a35373a2,982921872a25752,135375,\
087071175,903935537,987597,5845a8ab8,5045b05abb30,01984a8aba45,ab4a45b34941314,2512852b8458,04b0b345b2b151b,\
0250592b5458b85,9452b3,25a352345384,5a2524420,3a235a385458019,5a2524192942,845853351,045105,845853905035,945,\
4b749b9ab,0834979b79ab,1ab1b414074b,3143481a474bab4,4b79b492b912,9749b791b2b1083,b74b42240,b74b42834324,\
29a279237749,9a7974a27870207,37a3a274a1a040a,1a2874,491417713,491417081871,403743,487,9a8ab8,30939bb9a,01a0a88ab,\
31ab3a,12b1b99b8,30939b1292b9,02b80b,32b,23828aa89,9a2092,23828a0181a8,1a2,138918,091,038,";

/// Corner offsets, `corners[0..8]`.
const CORNERS: [[usize; 3]; 8] = [[0, 0, 0], [1, 0, 0], [1, 0, 1], [0, 0, 1], [0, 1, 0], [1, 1, 0], [1, 1, 1], [0, 1, 1]];

/// The two corners of each edge.
const EDGES: [[usize; 2]; 12] =
    [[0, 1], [1, 2], [2, 3], [3, 0], [4, 5], [5, 6], [6, 7], [7, 4], [0, 4], [1, 5], [2, 6], [3, 7]];

/// Vertices and triangle indices.
pub type Mesh = (Vec<[f32; 3]>, Vec<u32>);

/// port: DownsampleJob.Execute — the mean of eight cells, half the size.
fn halve(src: &[u8], [w, h, d]: [usize; 3]) -> (Vec<u8>, [usize; 3]) {
    let size = [w, h, d].map(|n| n.div_ceil(2).max(2));
    let mut out = Vec::with_capacity(size.iter().product());
    for z in 0..size[2] {
        for y in 0..size[1] {
            for x in 0..size[0] {
                let sum: u32 = CORNERS
                    .iter()
                    .map(|c| {
                        let at = [(2 * x + c[0]).min(w - 1), (2 * y + c[1]).min(h - 1), (2 * z + c[2]).min(d - 1)];
                        u32::from(src[at[0] + w * (at[1] + h * at[2])])
                    })
                    .sum();
                out.push((sum >> 3) as u8);
            }
        }
    }
    clear_boundaries(&mut out, size);
    (out, size)
}

/// port: MarchingCubesGenerator.ScheduleMarchChain — `gridOffset` and `gridScale` place it; `level` is `ColliderMipLevel`.
pub fn collision_mesh(cells: &[u8], grid: [usize; 3], offset: [f32; 3], scale: f32, level: u32) -> Mesh {
    let (mut cells, mut size) = (cells.to_vec(), grid);
    for _ in 0..level {
        (cells, size) = halve(&cells, size);
    }
    let step = (1u32 << level) as f32;
    let origin = [0, 1, 2].map(|i| (grid[i] as f32 * 0.5 + offset[i] - (step - 1.0) * 0.5) / step);
    march(&cells, size, origin, scale * step)
}

/// port: MarchFloatGenerateTrianglesJob.Execute
/// port: ProcessTrianglesJob.Execute
fn march(cells: &[u8], [w, h, d]: [usize; 3], origin: [f32; 3], scale: f32) -> Mesh {
    let table: Vec<&[u8]> = TRIANGLES.split(',').map(str::as_bytes).collect();
    let mut by_edge = vec![u32::MAX; cells.len() * 3];
    let (mut vertices, mut indices): Mesh = Default::default();
    for (z, y, x) in (0..d - 1).flat_map(|z| (0..h - 1).flat_map(move |y| (0..w - 1).map(move |x| (z, y, x)))) {
        let corner = CORNERS.map(|c| [x + c[0], y + c[1], z + c[2]]);
        let index = corner.map(|c| c[0] + w * (c[1] + h * c[2]));
        let mask = (0..8).filter(|&i| cells[index[i]] < ISO).map(|i| 1 << i).sum::<usize>();
        for digit in table[mask] {
            let edge = usize::from(if digit.is_ascii_digit() { digit - b'0' } else { digit - b'a' + 10 });
            let [a, b] = EDGES[edge];
            let (lo, hi) = if index[a] < index[b] { (a, b) } else { (b, a) };
            let axis = (0..3).find(|&i| corner[lo][i] != corner[hi][i]).unwrap_or(0);
            let slot = &mut by_edge[3 * index[lo] + axis];
            if *slot == u32::MAX {
                *slot = vertices.len() as u32;
                let [from, to] = [lo, hi].map(|c| f32::from(cells[index[c]]));
                let t = ((f32::from(ISO) - from) / (to - from)).clamp(0.0, 1.0);
                let mut at = corner[lo].map(|c| c as f32);
                at[axis] += t;
                vertices.push([0, 1, 2].map(|i| (at[i] - origin[i]) * scale));
            }
            indices.push(*slot);
        }
    }
    (vertices, indices)
}
