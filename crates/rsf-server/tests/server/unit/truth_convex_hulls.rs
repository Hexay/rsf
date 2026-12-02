use rsf_server::truth::convex_hulls::ConvexHulls;

#[test]
fn convex_hull_record_tail() {
    let j = r#"{"cars":[],"hulls":{"M":{
        "aabb":["00000001","00000002","00000003","00000004","00000005","00000006"],"com":["0","0","0"],"nbEdges":32774,
        "internal":["0","0","0","0"],"vertices":["a","b","c","d","e","f"],
        "polygons":[["1","2","3","4","00030000"]],"index":[0,1,0],
        "massInfo":["10","11","12","13","14","15","16","17","18","19","1a","1b","1c"]}}}"#;
    let h = ConvexHulls::from_json(j).unwrap();
    let m = h.get("M").unwrap();
    assert_eq!(m.nb_edges, 0x8006);
    assert_eq!(m.vertices, vec![[0xa, 0xb, 0xc], [0xd, 0xe, 0xf]]);
    assert_eq!(m.polygons[0][4] >> 16 & 0xff, 3);
    let tail = m.record_tail();
    assert_eq!(&tail[..6], &[1, 2, 3, 4, 5, 6]);
    assert_eq!(tail[6], 0x10);
    assert_eq!(tail[19], 2);
    assert_eq!(&tail[20..], &[0xa, 0xb, 0xc, 0xd, 0xe, 0xf]);
    assert!(h.get("N").is_none());
    assert!(ConvexHulls::from_json(r#"{"hulls":{"M":{"aabb":["1"]}}}"#).is_err());
}
