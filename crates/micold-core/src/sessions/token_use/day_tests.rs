use super::*;
use crate::sessions::token_use::Opener;

fn kinds(n: u64) -> Kinds {
    Kinds {
        input: n,
        ..Kinds::default()
    }
}

fn owner(thing: Thing, name: &str) -> Owner {
    Owner::new(Source::Conversation, PartKind::ToolOutputs, thing, name)
}

fn record(id: &str, model: &str, n: u64) -> UseRecord {
    let o = owner(Thing::Tool, "Bash");
    UseRecord {
        id: id.into(),
        at: 10,
        opener: Opener::User,
        turn_at: 5,
        starts_turn: false,
        subagent: false,
        model: model.into(),
        effort: Some("high".into()),
        kinds: kinds(n),
        excess: Kinds::default(),
        context: n,
        sources: vec![(o.clone(), kinds(n))],
        startup: vec![(o.clone(), 3)],
        used: vec![o],
        tools: vec![(
            "Bash".into(),
            ToolUse {
                calls: 1,
                added: n,
                ..ToolUse::default()
            },
        )],
        savings: vec![],
    }
}

fn saving(key: &str, id: &str, tokens: u64) -> Saving {
    Saving {
        rule: Rule::OversizedOutput,
        key: key.into(),
        owner: owner(Thing::Command, key),
        id: id.into(),
        began_at: 1,
        cases: 1,
        tokens,
        weighted: tokens * 100,
    }
}

fn entry_of(id: &str, tokens: u64, requests: u64) -> Entry {
    Entry {
        id: id.into(),
        request_id: "msg_1".into(),
        began_at: 1,
        label: "git log".into(),
        context: 0,
        tokens,
        requests,
        carried: 0,
        weighted: tokens,
        extra: Extra::None,
    }
}

#[test]
fn a_record_is_added_to_its_cell_sources_and_tools() {
    let mut day = DayUse::default();
    day.add_record(Part::Plan, &record("a", "m", 100));
    let mut second = record("b", "m", 50);
    second.subagent = true;
    second.excess = kinds(7);
    day.add_record(Part::Plan, &second);
    day.add_turn(Part::Plan);

    let cell = &day.parts[&Cell {
        part: Part::Plan,
        model: "m".into(),
        effort: Some("high".into()),
    }];
    assert_eq!((cell.kinds, cell.requests), (kinds(150), 2));
    assert_eq!(day.turns[&Part::Plan], 1);
    assert_eq!((day.subagents, day.excess), (kinds(50), kinds(7)));
    let source = &day.sources[&owner(Thing::Tool, "Bash")];
    assert_eq!(source.kinds, kinds(150));
    assert_eq!((source.startup, source.contexts, source.uses), (6, 2, 2));
    assert_eq!(day.tools["Bash"].calls, 2);
    assert_eq!(day.peak, (100, 10));
}

#[test]
fn savings_add_up_and_keep_the_largest_case() {
    let mut day = DayUse::default();
    day.add_saving(&saving("git log", "t1", 10));
    day.add_saving(&saving("git log", "t2", 30));
    day.add_saving(&saving("git log", "t3", 20));
    let (_, row) = day.savings.iter().next().unwrap();
    assert_eq!((row.cases, row.tokens, row.weighted), (3, 60, 6_000));
    assert_eq!(row.id, "t2");
    // Carrying a case on never makes it the largest.
    day.add_saving(&Saving {
        cases: 0,
        ..saving("git log", "t4", 500)
    });
    assert_eq!(day.savings.values().next().unwrap().id, "t2");
}

#[test]
fn an_entry_replaces_the_one_of_its_id_and_is_never_added() {
    let mut day = DayUse::default();
    day.add_entry(EntryKind::Output, &entry_of("t1", 10, 2));
    day.add_entry(EntryKind::Output, &entry_of("t1", 99, 1));
    assert_eq!(day.outputs, vec![entry_of("t1", 10, 2)]);
    day.add_entry(EntryKind::Output, &entry_of("t1", 12, 2));
    assert_eq!(day.outputs, vec![entry_of("t1", 12, 2)]);
}

#[test]
fn a_list_keeps_its_twenty_largest_and_says_so() {
    let mut day = DayUse::default();
    for i in 0..22 {
        day.add_entry(EntryKind::Read, &entry_of(&format!("t{i}"), i, 1));
    }
    day.limit();
    assert_eq!(day.reads.len(), 20);
    assert!(day.reads.iter().all(|e| e.tokens >= 2));
    assert_eq!(day.cut, vec![EntryKind::Read]);
}

#[test]
fn folding_keeps_the_sums_and_the_used_names() {
    let mut day = DayUse::default();
    for i in 0..110u64 {
        let name = format!("tool{i:03}");
        let mut r = record(&format!("r{i}"), "m", i + 1);
        r.sources = vec![(owner(Thing::Tool, &name), kinds(i + 1))];
        r.startup = vec![(owner(Thing::Tool, &name), 1)];
        // Only the smallest was used.
        r.used = if i == 0 {
            vec![owner(Thing::Tool, &name)]
        } else {
            vec![]
        };
        r.tools = vec![(
            name.clone(),
            ToolUse {
                added: i + 1,
                ..ToolUse::default()
            },
        )];
        day.add_record(Part::Plan, &r);
        day.add_saving(&Saving {
            owner: owner(Thing::Tool, &name),
            ..saving(&name, "t", i + 1)
        });
    }
    let total: u64 = (1..=110).sum();
    day.limit();

    assert_eq!(day.sources.len(), 101);
    assert_eq!(day.tools.len(), 101);
    assert_eq!(day.savings.len(), 101);
    assert!(day.sources.contains_key(&owner(Thing::Tool, "tool000")));
    assert!(!day.sources.contains_key(&owner(Thing::Tool, "tool001")));
    let other = &day.sources[&owner(Thing::Tool, OTHER)];
    assert_eq!(other.kinds, kinds(day.tools[OTHER].added));
    assert_eq!(
        day.sources.values().map(|s| s.kinds.total()).sum::<u64>(),
        total
    );
    assert_eq!(day.tools.values().map(|t| t.added).sum::<u64>(), total);
    assert_eq!(day.savings.values().map(|s| s.tokens).sum::<u64>(), total);
}

#[test]
fn a_part_is_never_folded() {
    let mut day = DayUse::default();
    for i in 0..120 {
        day.add_record(Part::CiFixes(i), &record("a", "m", 1));
    }
    day.limit();
    assert_eq!(day.parts.len(), 120);

    let mut day = DayUse::default();
    for i in 0..120u64 {
        day.add_record(Part::Plan, &record("a", &format!("m{i}"), i + 1));
    }
    day.add_record(Part::Ci, &record("a", "tiny", 1));
    day.limit();
    assert_eq!(day.parts.len(), 100);
    assert!(day.parts.keys().any(|c| c.model == "tiny"));
    assert!(day.parts.keys().any(|c| c.model == OTHER));
    let sum: u64 = day.parts.values().map(|u| u.kinds.total()).sum();
    assert_eq!(sum, (1..=120).sum::<u64>() + 1);
}

#[test]
fn every_variant_survives_the_compact_json() {
    let mut day = DayUse::default();
    for (i, part) in PARTS.into_iter().chain([Part::CiFixes(3)]).enumerate() {
        day.add_record(part, &record("a", "m", i as u64 + 1));
        day.add_turn(part);
    }
    for (i, thing) in THINGS.into_iter().enumerate() {
        let o = Owner::new(SOURCES[i % 4], PART_KINDS[i], thing, "n");
        day.sources.entry(o).or_default().uses = 1;
    }
    for (i, kind) in PART_KINDS.into_iter().enumerate() {
        let o = Owner::new(Source::Micold, kind, Thing::Other, "");
        day.sources.entry(o).or_default().startup = i as u64;
    }
    for rule in RULES {
        day.add_saving(&Saving {
            rule,
            ..saving("git log", "t1", 5)
        });
    }
    let extras = [
        Extra::Output {
            tool: "*other*".into(),
        },
        Extra::Read { reads: 4 },
        Extra::Rebuild {
            cause: "c".into(),
            owner: "o".into(),
        },
        Extra::Compaction {
            before: 9,
            after: 1,
            trigger: "manual".into(),
        },
        Extra::Agent {
            agent_type: "a".into(),
            own_total: 1,
            returned: 2,
            model: "m".into(),
        },
    ];
    for (kind, extra) in LISTS.into_iter().zip(extras) {
        let mut e = entry_of("x", 1, 1);
        e.extra = extra;
        day.add_entry(kind, &e);
    }
    day.cut = vec![EntryKind::Agent];
    let text = day.to_json().unwrap();
    assert!(text.starts_with("{\"v\":1,"));
    assert_eq!(DayUse::from_json(&text).unwrap(), day);
    assert!(DayUse::from_json(&text.replacen("\"v\":1", "\"v\":2", 1)).is_err());
}

/// The body of data-model.md's table: every limit reached at once.
#[test]
fn the_worst_body_is_at_most_200_000_bytes() {
    let big = 4_000_000_000u64;
    let wide = 1_000_000_000_000u64;
    let k = Kinds {
        input: big,
        write_5m: big,
        write_1h: big,
        read: big,
        output: big,
    };
    let name = |p: &str, i: usize, len: usize| format!("{p}{i:03}{}", "n".repeat(len - 4));
    let mut day = DayUse {
        subagents: k,
        excess: k,
        peak: (big, 1_800_000_000_000),
        ..DayUse::default()
    };
    // 101 names (with *other*) of six things; files have the long ones.
    let named = [
        (Thing::Tool, 64),
        (Thing::Server, 64),
        (Thing::Skill, 64),
        (Thing::Agent, 64),
        (Thing::Hook, 64),
        (Thing::Command, 64),
        (Thing::File, 96),
    ];
    for i in 0..100u32 {
        let part = Part::CiFixes(i % 20);
        let cell = Cell {
            part,
            model: name("m", (i % 25) as usize, 48),
            effort: Some(name("e", (i % 4) as usize, 8)),
        };
        day.parts.insert(
            cell,
            CellUse {
                kinds: k,
                requests: 100_000,
            },
        );
    }
    let source = SourceUse {
        kinds: k,
        startup: big,
        contexts: 100,
        uses: 100,
    };
    let mut rows = 0;
    'sources: for (thing, len) in named.into_iter().filter(|(t, _)| *t != Thing::File) {
        for i in 0..101 {
            day.sources.insert(owner(thing, &name("x", i, len)), source);
            rows += 1;
            if rows == 749 - 101 - 42 {
                break 'sources;
            }
        }
    }
    for i in 0..101 {
        let n = name("x", i, 64);
        let o = Owner::new(Source::Harness, PartKind::McpServer, Thing::Tool, n.clone());
        day.sources.insert(o, source);
        day.tools.insert(
            n,
            ToolUse {
                calls: 100_000,
                failed: 100,
                added: big,
                carried: big,
                added_weighted: wide,
                carried_weighted: wide,
                failed_tokens: big,
            },
        );
    }
    for i in 0..42 {
        let o = Owner::new(
            SOURCES[i % 4],
            PART_KINDS[i % 18],
            Thing::Step,
            format!("{i}"),
        );
        day.sources.insert(o, source);
    }
    let savings = [
        (Thing::Tool, 64, 101),
        (Thing::Command, 64, 101),
        (Thing::File, 96, 101),
        (Thing::Agent, 64, 101),
        (Thing::Other, 16, 8),
    ];
    for (thing, len, count) in savings {
        for i in 0..count {
            let n = name("x", i, len);
            day.savings.insert(
                SavingKey {
                    rule: Rule::OversizedOutput,
                    key: n.clone(),
                    owner: owner(thing, &n),
                },
                SavingUse {
                    cases: 100,
                    tokens: big,
                    weighted: wide,
                    id: "i".repeat(40),
                    largest: big,
                },
            );
        }
    }
    let extra = Extra::Agent {
        agent_type: "a".repeat(32),
        own_total: big,
        returned: big,
        model: "m".repeat(32),
    };
    for kind in LISTS {
        for i in 0..20 {
            let e = Entry {
                id: name("t", i, 40),
                request_id: name("r", i, 40),
                began_at: 1_800_000_000_000,
                label: "l".repeat(96),
                context: 10,
                tokens: big,
                requests: 1000,
                carried: big,
                weighted: wide,
                extra: match kind {
                    EntryKind::Agent => extra.clone(),
                    // A tool's name is a label: at most 64 bytes.
                    EntryKind::Output => Extra::Output {
                        tool: day.tools.keys().next().cloned().unwrap_or_default(),
                    },
                    _ => Extra::None,
                },
            };
            day.add_entry(kind, &e);
        }
    }
    let length = day.to_json().unwrap().len();
    println!("worst body: {length}");
    assert!(length <= 200_000, "{length}");
}
