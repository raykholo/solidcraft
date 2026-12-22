//! The Join/New Body test agrees with what the Join makes: one body, or a body in pieces.

use serde_json::Value;
use solidcraft_derive::json;

use super::{Addition, addition};
use crate::Session;

fn run(s: &mut Session, id: &str, params: Value) {
    if let Err(e) = s.execute(id, &params) {
        panic!("{id} {params}: {e}");
    }
}

/// Sketch `circles` (centre, radius) and `rects` (corners) on a plane at height `z`.
fn sketch(s: &mut Session, z: f64, name: &str, circles: &[([f64; 2], f64)], rects: &[([f64; 2], [f64; 2])]) {
    run(s, "sketch.create", json!({"plane": {"origin": [0, 0, z], "x_dir": [1, 0, 0], "y_dir": [0, 1, 0]}, "name": name}));
    for (c, r) in circles {
        run(s, "sketch.circle.center", json!({"center": c, "radius": r}));
    }
    for (p0, p1) in rects {
        run(s, "sketch.rectangle.two_point", json!({"p0": p0, "p1": p1}));
    }
    run(s, "sketch.finish", json!({}));
}

fn extrude(sketch: &str, point: [f64; 2], distance: f64) -> Vec<(String, Value)> {
    vec![("solid.extrude".to_string(), json!({"sketch": sketch, "profiles": [{"point": point}], "distance": distance, "operation": "new"}))]
}

/// The pieces of every body after running `cmds` as a Join for real.
fn pieces_after_join(s: &Session, cmds: &[(String, Value)]) -> Vec<usize> {
    let mut t = s.scratch();
    for (id, p) in cmds {
        let mut p = p.clone();
        p["operation"] = json!("join");
        run(&mut t, id, p);
    }
    t.model.state().bodies.iter().map(|b| b.body.lumps().map_or(1, |l| l.len())).collect()
}

/// The verdict (does the material join?), checked against the Join's own result: one body in one
/// piece, or not.
fn verdict(label: &str, s: &Session, cmds: &[(String, Value)]) -> bool {
    let one = addition(s, cmds, false).unwrap_or_else(|| panic!("{label}: no verdict")) != Addition::Apart;
    let before: Vec<usize> = s.model.state().bodies.iter().map(|b| b.body.lumps().map_or(1, |l| l.len())).collect();
    let after = pieces_after_join(s, cmds);
    // Joined: no new body, and no body in more pieces than before (a bridge leaves fewer).
    let joined = after.len() == before.len() && after.iter().zip(&before).all(|(a, b)| a <= b);
    assert_eq!(one, joined, "{label}: verdict {one}, pieces {before:?} -> {after:?}");
    one
}

/// A 40 × 40 × 10 block centred on the origin with a 5 mm radius hole through it.
fn holed_block() -> Session {
    let mut s = Session::default();
    run(&mut s, "solid.box", json!({"length": 40, "width": 40, "height": 10, "corner": [-20, -20, 0], "body_name": "Base"}));
    sketch(&mut s, 0.0, "Hole", &[([0.0, 0.0], 5.0)], &[]);
    run(&mut s, "solid.extrude", json!({"sketch": "Hole", "profiles": [{"point": [0, 0]}], "distance": 10, "operation": "cut"}));
    s
}

fn cube() -> Session {
    let mut s = Session::default();
    run(&mut s, "solid.box", json!({"length": 10, "width": 10, "height": 10, "body_name": "Base"}));
    s
}

#[test]
fn material_on_a_body_away_from_its_centre_joins() {
    // A ring round a hole: its centre is over the hole, its material on the face.
    let mut s = holed_block();
    sketch(&mut s, 10.0, "Ring", &[([0.0, 0.0], 5.0), ([0.0, 0.0], 10.0)], &[]);
    assert!(verdict("ring round a hole", &s, &extrude("Ring", [7.5, 0.0], 5.0)));
    // A pin filling the bore: it meets the body only on the bore's round wall.
    sketch(&mut s, 0.0, "Pin", &[([0.0, 0.0], 5.0)], &[]);
    assert!(verdict("pin filling the bore", &s, &extrude("Pin", [0.0, 0.0], 10.0)));
    // A block against a side wall, all of it or half of it, and one standing past an edge.
    let mut s = cube();
    sketch(&mut s, 0.0, "Side", &[], &[([10.0, 0.0], [20.0, 10.0]), ([10.0, 15.0], [20.0, 25.0])]);
    assert!(verdict("block against a side wall", &s, &extrude("Side", [15.0, 5.0], 10.0)));
    sketch(&mut s, 0.0, "Half", &[], &[([10.0, 5.0], [20.0, 15.0])]);
    assert!(verdict("block half against a side wall", &s, &extrude("Half", [15.0, 10.0], 5.0)));
    sketch(&mut s, 10.0, "Ledge", &[], &[([8.0, 0.0], [30.0, 10.0])]);
    assert!(verdict("block past an edge", &s, &extrude("Ledge", [20.0, 5.0], 5.0)));
}

#[test]
fn material_apart_stays_a_new_body() {
    let mut s = holed_block();
    // A pin in the bore with room round it: inside the block's box, touching nothing.
    sketch(&mut s, 0.0, "Thin", &[([0.0, 0.0], 4.0)], &[]);
    assert!(!verdict("pin clear in the bore", &s, &extrude("Thin", [0.0, 0.0], 10.0)));
    let mut s = cube();
    sketch(&mut s, 0.0, "Far", &[], &[([30.0, 0.0], [40.0, 10.0])]);
    assert!(!verdict("block away from the cube", &s, &extrude("Far", [35.0, 5.0], 10.0)));
    sketch(&mut s, 0.0, "Gap", &[], &[([10.1, 0.0], [20.0, 10.0])]);
    assert!(!verdict("block 0.1 mm off a side wall", &s, &extrude("Gap", [15.0, 5.0], 10.0)));
}

#[test]
fn hairline_gaps_follow_the_join() {
    // Material closer than the contact test's tolerance: whatever the Join makes of it, the
    // verdict says the same (`verdict` checks).
    let mut s = cube();
    for (i, gap) in [0.001, 0.01].into_iter().enumerate() {
        let name = format!("Gap{i}");
        sketch(&mut s, 0.0, &name, &[], &[([10.0 + gap, 0.0], [20.0, 10.0])]);
        verdict(&format!("block {gap} mm off a side wall"), &s, &extrude(&name, [15.0, 5.0], 10.0));
    }
    let mut s = holed_block();
    sketch(&mut s, 0.0, "Close", &[([0.0, 0.0], 4.99)], &[]);
    verdict("pin 0.01 mm clear in the bore", &s, &extrude("Close", [0.0, 0.0], 10.0));
}

#[test]
fn a_bridge_between_pieces_joins_them() {
    // Two pieces of one body (a Join apart, kept with its warning) and a block across them.
    let mut s = cube();
    run(&mut s, "solid.box", json!({"length": 10, "width": 10, "height": 10, "corner": [20, 0, 0], "operation": "join"}));
    assert_eq!(s.model.state().bodies.len(), 1);
    sketch(&mut s, 10.0, "Bridge", &[], &[([5.0, 0.0], [25.0, 10.0])]);
    assert!(verdict("bridge", &s, &extrude("Bridge", [15.0, 5.0], 5.0)));
}

#[test]
fn material_inside_a_body_adds_nothing() {
    let s = cube();
    let box_at = |corner: [f64; 3], size: f64| {
        vec![("solid.box".to_string(), json!({"length": size, "width": size, "height": size, "corner": corner, "operation": "new"}))]
    };
    assert_eq!(addition(&s, &box_at([2.0, 2.0, 2.0], 4.0), true), Some(Addition::Inside), "a box inside the cube");
    assert_eq!(addition(&s, &box_at([2.0, 2.0, 6.0], 4.0), true), Some(Addition::Inside), "a box sunk flush with the top");
    assert_eq!(addition(&s, &box_at([2.0, 2.0, 8.0], 4.0), true), Some(Addition::Joins), "a box standing out of the top");
    assert_eq!(addition(&s, &box_at([2.0, 2.0, 10.0], 4.0), true), Some(Addition::Joins), "a box on the top");
    assert_eq!(addition(&s, &box_at([20.0, 2.0, 2.0], 4.0), true), Some(Addition::Apart), "a box apart");
    // A revolve whose volume sits inside the cube: a ring round its middle, inside its walls.
    let mut s = cube();
    run(&mut s, "sketch.create", json!({"plane": {"origin": [0, 5, 0], "x_dir": [1, 0, 0], "y_dir": [0, 0, 1]}, "name": "Section"}));
    run(&mut s, "sketch.rectangle.two_point", json!({"p0": [6, 4], "p1": [7, 6]}));
    run(&mut s, "sketch.finish", json!({}));
    let ring = |x: f64| {
        vec![(
            "solid.revolve".to_string(),
            json!({"sketch": "Section", "profiles": [0], "axis": {"origin": [x, 5, 0], "dir": [0, 0, 1]}, "angle": "360 deg", "operation": "new"}),
        )]
    };
    assert_eq!(addition(&s, &ring(5.0), true), Some(Addition::Inside), "a ring inside the cube");
}

#[test]
fn no_verdict_without_an_operation_or_a_body() {
    let s = Session::default();
    assert_eq!(addition(&s, &[("solid.box".into(), json!({"length": 1, "width": 1, "height": 1, "operation": "new"}))], false), None);
    let s = cube();
    assert_eq!(addition(&s, &[("solid.fillet".into(), json!({"edges": [[10, 0, 5]], "radius": 1}))], false), None);
    assert_eq!(addition(&s, &[("solid.combine".into(), json!({"target": "Base", "tools": [], "operation": "join"}))], false), None);
    // A cut keeps its operation: nothing to choose.
    assert_eq!(addition(&s, &[("solid.box".into(), json!({"length": 1, "width": 1, "height": 1, "operation": "cut"}))], false), None);
    // A primitive placed apart, whichever of New Body and Join it has.
    let apart = json!({"length": 5, "width": 5, "height": 5, "corner": [20, 0, 0], "operation": "join"});
    assert_eq!(addition(&s, &[("solid.box".into(), apart)], false), Some(Addition::Apart));
}

#[test]
fn hidden_bodies_are_out_of_scope() {
    let mut s = cube();
    assert_eq!(crate::shown_scope(&s), None, "all shown: nothing to narrow");
    run(&mut s, "solid.box", json!({"length": 10, "width": 10, "height": 10, "corner": [30, 0, 0], "operation": "new", "body_name": "Other"}));
    run(&mut s, "browser.visibility", json!({"items": ["Base"], "visible": false}));
    assert_eq!(crate::shown_scope(&s), Some(vec!["Other".to_string()]));
    // A block on the hidden cube, with the shown bodies as its targets: apart from all of them.
    let on_hidden = json!({"length": 4, "width": 4, "height": 4, "corner": [2, 2, 10], "operation": "new", "targets": ["Other"]});
    assert_eq!(addition(&s, &[("solid.box".into(), on_hidden)], false), Some(Addition::Apart));
    run(&mut s, "browser.visibility", json!({"items": ["Other"], "visible": false}));
    assert_eq!(crate::shown_scope(&s), Some(Vec::new()), "nothing shown");
}

/// A Join To Object that keeps the body it runs to apart still gets a verdict: its New Body run
/// leaves that Join-only choice out rather than being refused.
#[test]
fn a_join_to_object_with_its_body_apart_gets_a_verdict() {
    let mut s = Session::default();
    run(&mut s, "solid.box", json!({"length": 20, "width": 20, "height": 20, "corner": [30, 0, 0], "body_name": "Box"}));
    sketch(&mut s, 0.0, "Base", &[], &[([0.0, 0.0], [10.0, 10.0])]);
    let cmds = vec![(
        "solid.extrude".to_string(),
        json!({"sketch": "Base", "profiles": [{"point": [5, 5]}], "to": [40, 10, 20], "operation": "join", "to_body_apart": true}),
    )];
    assert_eq!(addition(&s, &cmds, false), Some(Addition::Apart));
}

/// The issue's rounded end and tangent neck, rotated five degrees about its bore.
#[test]
fn ring_under_rotated_rod_end_with_shared_bore_joins() {
    let mut s = Session::default();
    run(&mut s, "sketch.create", json!({"plane":{"origin":[0,0,-2.5],"x_dir":[1,0,0],"y_dir":[0,1,0]},"name":"Rod"}));
    run(&mut s, "sketch.arc.three_point", json!({"start":[30.954185,-4.430732],"through":[40.977168,0.522934],"end":[30.246262,3.660871]}));
    run(&mut s, "sketch.arc.three_point", json!({"start":[30.246262,3.660871],"through":[28.373866,2.058865],"end":[26.015459,1.344574]}));
    run(&mut s, "sketch.line", json!({"points":[[26.015459,1.344574],[-0.051804,-0.936016],[0.318175,-5.164886],[26.385437,-2.884296]]}));
    run(&mut s, "sketch.arc.three_point", json!({"start":[26.385437,-2.884296],"through":[28.83205,-3.178202],"end":[30.954185,-4.430732]}));
    run(&mut s, "sketch.circle.center", json!({"center":[35,0],"radius":4}));
    run(&mut s, "sketch.finish", json!({}));
    run(&mut s, "solid.extrude", json!({"distance":5,"operation":"new","body_name":"Rod","name":"Rod"}));
    let before = solidcraft_kernel::measure(&s.model.state().body("Rod").unwrap().body).unwrap().volume;
    sketch(&mut s, -3.175, "Ring", &[([35., 0.], 6.), ([35., 0.], 4.)], &[]);
    run(&mut s, "solid.extrude", json!({"distance":0.675,"operation":"join","targets":["Rod"],"name":"Ring"}));
    assert_eq!(s.model.state().bodies.len(), 1);
    let state = s.model.state();
    let rod = &state.body("Rod").unwrap().body;
    assert_eq!(rod.lumps().unwrap().len(), 1);
    let after = solidcraft_kernel::measure(rod).unwrap().volume;
    // The ring occupies z = -3.175 .. -2.5, meeting the rod only on its
    // lower face. Its added volume is pi * (6² - 4²) * 0.675 mm³.
    let expected = std::f64::consts::PI * (36. - 16.) * 0.675;
    assert!((after - before - expected).abs() < 1e-5, "added volume: {}, expected: {expected}", after - before);
}

/// Six-decimal points from #24636, turned 20 degrees about (35, 0).
#[test]
fn ring_under_rounded_20_degree_rod_end_with_shared_bore_joins() {
    let commands = json!([
        {
            "command": "sketch.create",
            "params": {
                "plane": {
                    "origin": [
                        0,
                        0,
                        -2.5
                    ],
                    "x_dir": [
                        1,
                        0,
                        0
                    ],
                    "y_dir": [
                        0,
                        1,
                        0
                    ]
                },
                "name": "Rod"
            }
        },
        {
            "command": "sketch.arc.three_point",
            "params": {
                "start": [
                    32.238801,
                    -5.326892
                ],
                "through": [
                    40.638156,
                    2.05212
                ],
                "end": [
                    29.460739,
                    2.305772
                ]
            }
        },
        {
            "command": "sketch.arc.three_point",
            "params": {
                "start": [
                    29.460739,
                    2.305772
                ],
                "through": [
                    28.066773,
                    0.273741
                ],
                "end": [
                    25.973598,
                    -1.026612
                ]
            }
        },
        {
            "command": "sketch.line",
            "params": {
                "points": [
                    [
                        25.973598,
                        -1.026612
                    ],
                    [
                        1.384816,
                        -9.976196
                    ],
                    [
                        2.8367,
                        -13.965214
                    ],
                    [
                        27.425482,
                        -5.015629
                    ]
                ]
            }
        },
        {
            "command": "sketch.arc.three_point",
            "params": {
                "start": [
                    27.425482,
                    -5.015629
                ],
                "through": [
                    29.864797,
                    -4.66629
                ],
                "end": [
                    32.238801,
                    -5.326892
                ]
            }
        },
        {
            "command": "sketch.circle.center",
            "params": {
                "center": [
                    35.0,
                    0.0
                ],
                "radius": 4
            }
        },
        {
            "command": "sketch.finish",
            "params": {}
        },
        {
            "command": "solid.extrude",
            "params": {
                "distance": 5,
                "operation": "new",
                "body_name": "Rod",
                "name": "Rod"
            }
        },
        {
            "command": "sketch.create",
            "params": {
                "plane": {
                    "origin": [
                        0,
                        0,
                        -3.175
                    ],
                    "x_dir": [
                        1,
                        0,
                        0
                    ],
                    "y_dir": [
                        0,
                        1,
                        0
                    ]
                },
                "name": "Ring"
            }
        },
        {
            "command": "sketch.circle.center",
            "params": {
                "center": [
                    35.0,
                    0.0
                ],
                "radius": 6.0
            }
        },
        {
            "command": "sketch.circle.center",
            "params": {
                "center": [
                    35.0,
                    0.0
                ],
                "radius": 4
            }
        },
        {
            "command": "sketch.finish",
            "params": {}
        },
        {
            "command": "solid.extrude",
            "params": {
                "distance": 0.675,
                "operation": "join",
                "targets": [
                    "Rod"
                ],
                "name": "Ring"
            }
        }
    ]);
    let mut s = Session::default();
    for command in commands.as_array().unwrap() {
        run(&mut s, command["command"].as_str().unwrap(), command["params"].clone());
    }
    assert_eq!(s.model.state().bodies.len(), 1);
    let state = s.model.state();
    let rod = &state.body("Rod").unwrap().body;
    assert_eq!(rod.lumps().unwrap().len(), 1);
    assert_eq!(rod.open_edge_count().unwrap(), 0, "joined rod must be closed");
    let volume = solidcraft_kernel::measure(rod).unwrap().volume;
    // Green's theorem: each line contributes cross(a,b)/2; each circular
    // arc contributes (cross(centre,b-a) + radius² * signed_sweep)/2.
    // The rounded outline encloses 239.374985127649 mm². Subtract the
    // radius-4 bore, extrude 5 mm, then add the 0.675-mm annulus.
    let expected = (239.374985127649 - std::f64::consts::PI * 16.) * 5. + std::f64::consts::PI * 20. * 0.675;
    assert!((volume - expected).abs() < 1e-4, "volume: {volume}, expected: {expected}");
}

/// Six-decimal points from #24636, turned 30 degrees about (35, 0).
#[test]
fn ring_under_rounded_30_degree_rod_end_with_shared_bore_joins() {
    let commands = json!([
        {
            "command": "sketch.create",
            "params": {
                "plane": {
                    "origin": [
                        0,
                        0,
                        -2.5
                    ],
                    "x_dir": [
                        1,
                        0,
                        0
                    ],
                    "y_dir": [
                        0,
                        1,
                        0
                    ]
                },
                "name": "Rod"
            }
        },
        {
            "command": "sketch.arc.three_point",
            "params": {
                "start": [
                    33.205755,
                    -5.725442
                ],
                "through": [
                    40.196152,
                    3.0
                ],
                "end": [
                    29.144499,
                    1.308859
                ]
            }
        },
        {
            "command": "sketch.arc.three_point",
            "params": {
                "start": [
                    29.144499,
                    1.308859
                ],
                "through": [
                    28.124569,
                    -0.93436
                ],
                "end": [
                    26.288999,
                    -2.578433
                ]
            }
        },
        {
            "command": "sketch.line",
            "params": {
                "points": [
                    [
                        26.288999,
                        -2.578433
                    ],
                    [
                        3.627855,
                        -15.661851
                    ],
                    [
                        5.750367,
                        -19.338149
                    ],
                    [
                        28.411511,
                        -6.254732
                    ]
                ]
            }
        },
        {
            "command": "sketch.arc.three_point",
            "params": {
                "start": [
                    28.411511,
                    -6.254732
                ],
                "through": [
                    30.753105,
                    -5.487118
                ],
                "end": [
                    33.205755,
                    -5.725442
                ]
            }
        },
        {
            "command": "sketch.circle.center",
            "params": {
                "center": [
                    35.0,
                    0.0
                ],
                "radius": 4
            }
        },
        {
            "command": "sketch.finish",
            "params": {}
        },
        {
            "command": "solid.extrude",
            "params": {
                "distance": 5,
                "operation": "new",
                "body_name": "Rod",
                "name": "Rod"
            }
        },
        {
            "command": "sketch.create",
            "params": {
                "plane": {
                    "origin": [
                        0,
                        0,
                        -3.175
                    ],
                    "x_dir": [
                        1,
                        0,
                        0
                    ],
                    "y_dir": [
                        0,
                        1,
                        0
                    ]
                },
                "name": "Ring"
            }
        },
        {
            "command": "sketch.circle.center",
            "params": {
                "center": [
                    35.0,
                    0.0
                ],
                "radius": 6.0
            }
        },
        {
            "command": "sketch.circle.center",
            "params": {
                "center": [
                    35.0,
                    0.0
                ],
                "radius": 4
            }
        },
        {
            "command": "sketch.finish",
            "params": {}
        },
        {
            "command": "solid.extrude",
            "params": {
                "distance": 0.675,
                "operation": "join",
                "targets": [
                    "Rod"
                ],
                "name": "Ring"
            }
        }
    ]);
    let mut s = Session::default();
    for command in commands.as_array().unwrap() {
        run(&mut s, command["command"].as_str().unwrap(), command["params"].clone());
    }
    assert_eq!(s.model.state().bodies.len(), 1);
    let state = s.model.state();
    let rod = &state.body("Rod").unwrap().body;
    assert_eq!(rod.lumps().unwrap().len(), 1);
    assert_eq!(rod.open_edge_count().unwrap(), 0, "joined rod must be closed");
    let volume = solidcraft_kernel::measure(rod).unwrap().volume;
    // Green's theorem: each line contributes cross(a,b)/2; each circular
    // arc contributes (cross(centre,b-a) + radius² * signed_sweep)/2.
    // The rounded outline encloses 239.374988878706 mm². Subtract the
    // radius-4 bore, extrude 5 mm, then add the 0.675-mm annulus.
    let expected = (239.374988878706 - std::f64::consts::PI * 16.) * 5. + std::f64::consts::PI * 20. * 0.675;
    assert!((volume - expected).abs() < 1e-4, "volume: {volume}, expected: {expected}");
}
