pub mod cloud;
pub mod constants;
pub mod data;
pub mod import;
pub mod ocr;
pub mod operator;
pub mod planner;
pub mod storage;
pub mod types;
pub mod updater;

#[cfg(test)]
mod tests {
    use super::constants::{LMD_ID, SAVE_VERSION};
    use super::data::{discover_data_dir, load_game_data};
    use super::operator::{
        change_level, change_mastery, change_owned, change_promotion, change_skill_level, clamp,
        default_operator_object, max_level, max_promotion, max_skill_level,
        module_level_requirement, num_skills,
    };
    use super::planner::{
        auto_detect_craftable, battle_record_plan, build_material_plan, can_craft_one, craft_one,
        goal_view, leveling_cost, penguin_stats_export,
    };
    use super::storage::{
        DesktopPrefs, backup_path_for, create_default_state, load_prefs, load_save_with_backup,
        normalize_state, parse_save, save_prefs, save_to_path, serialize_save,
    };
    use super::types::{Depot, GameData, PlannerGoal, PlannerSettings, Roster};
    use serde_json::json;
    use std::collections::BTreeMap;

    fn test_data() -> GameData {
        let dir = discover_data_dir().expect("public/data should be discoverable from workspace");
        load_game_data(&dir).expect("game data JSONs should deserialize cleanly")
    }

    fn make_goal(op_id: &str) -> PlannerGoal {
        PlannerGoal {
            id: format!("test-{op_id}"),
            op_id: op_id.to_string(),
            order: 0,
            elite: None,
            level: None,
            skill_level: None,
            masteries: None,
            modules: None,
        }
    }

    #[test]
    fn loads_all_game_data() {
        let data = test_data();
        assert!(data.operators.len() >= 400);
        assert!(data.items.len() >= 50);
        assert!(data.operator_map.contains_key("char_172_svrash"));
        assert!(data.item_map.contains_key(LMD_ID));
    }

    #[test]
    fn leveling_cost_matches_reference_totals() {
        let r6 = leveling_cost(6, 0, 1, 2, 90);
        assert_eq!(r6.exp, 1_111_400);
        assert_eq!(r6.lmd, 1_334_796);
        assert_eq!(r6.leveling_lmd, 1_124_796);
        assert_eq!(r6.elite_lmd, 210_000);

        let r5 = leveling_cost(5, 0, 1, 2, 80);
        assert_eq!(r5.exp, 734_400);
        assert_eq!(r5.lmd, 819_325);

        let r4 = leveling_cost(4, 0, 1, 2, 70);
        assert_eq!(r4.exp, 484_000);
        assert_eq!(r4.lmd, 482_003);

        let r3 = leveling_cost(3, 0, 1, 1, 55);
        assert_eq!(r3.exp, 115_400);
        assert_eq!(r3.lmd, 104_040);

        let r6_mid = leveling_cost(6, 1, 30, 2, 90);
        assert_eq!(r6_mid.exp, 1_062_408);
        assert_eq!(r6_mid.lmd, 1_263_293);

        let r5_e2 = leveling_cost(5, 2, 1, 2, 80);
        assert_eq!(r5_e2.exp, 495_000);
        assert_eq!(r5_e2.lmd, 447_378);

        let zero = leveling_cost(6, 0, 1, 0, 1);
        assert_eq!(zero.exp, 0);
        assert_eq!(zero.lmd, 0);
    }

    #[test]
    fn goal_view_and_material_plan_match_ts_behavior() {
        let data = test_data();
        let svrash = "char_172_svrash";
        let op_data = &data.operator_map[svrash];

        let mut roster = Roster::new();
        roster.insert(svrash.to_string(), default_operator_object(op_data, true));

        let mut goal = make_goal(svrash);
        goal.elite = Some(2);
        goal.level = Some(90);
        goal.skill_level = Some(7);
        goal.masteries = Some(BTreeMap::from([("0".to_string(), 3)]));

        let view = goal_view(&goal, &roster, &data).expect("SilverAsh goal view");
        assert!(!view.complete);
        assert_eq!(
            view.tasks
                .iter()
                .filter(|t| matches!(t.kind, super::types::GoalKind::Elite))
                .count(),
            2
        );

        let settings = PlannerSettings {
            include_crafting: false,
            ignore_lmd: false,
            show_battle_records: false,
            crafting_items: vec![],
        };
        let plan = build_material_plan(&[goal.clone()], &roster, &data, &Depot::new(), &settings);
        assert_eq!(plan.total_exp, 1_111_400);
        assert_eq!(plan.total_lmd, 1_334_796);
        assert!(!plan.rows.is_empty());

        let craftable = auto_detect_craftable(&plan);
        assert!(!craftable.is_empty());

        let craft_settings = PlannerSettings {
            include_crafting: true,
            ignore_lmd: false,
            show_battle_records: true,
            crafting_items: craftable.clone(),
        };
        let crafted_plan =
            build_material_plan(&[goal], &roster, &data, &Depot::new(), &craft_settings);
        assert!(crafted_plan.rows.iter().any(|r| r.is_parent));
        assert!(crafted_plan.total_lmd >= plan.total_lmd);

        let pg = penguin_stats_export(&plan, &Depot::new(), &data);
        assert_eq!(pg.doc_type, "@penguin-statistics/planner/config");
        assert!(!pg.items.is_empty());
    }

    #[test]
    fn crafting_one_batch_updates_depot() {
        let data = test_data();
        let item_id = "30014"; // Orirock Concentration
        let item = &data.item_map[item_id];
        let ings = item.ingredients.as_ref().unwrap();

        let mut depot = Depot::new();
        assert!(!can_craft_one(item_id, &depot, &data, false));

        for ing in ings {
            depot.insert(ing.id.clone(), ing.quantity + 10);
        }
        assert!(can_craft_one(item_id, &depot, &data, false));
        assert!(craft_one(item_id, &mut depot, &data));
        assert_eq!(
            depot.get(item_id).copied().unwrap_or(0),
            item.yield_count.unwrap_or(1)
        );
    }

    #[test]
    fn operator_rules_and_clamping() {
        let data = test_data();
        let svrash = &data.operator_map["char_172_svrash"];
        assert_eq!(clamp(0, -5, 10), 0);
        assert_eq!(max_level(6, 0), 50);
        assert_eq!(max_level(6, 2), 90);
        assert_eq!(max_promotion(3), 1);
        assert_eq!(max_skill_level(0), 4);
        assert_eq!(module_level_requirement(6), 60);
        assert_eq!(num_skills(svrash), 3);

        let owned = default_operator_object(svrash, true);
        let disowned = change_owned(&owned, false);
        assert_eq!(disowned.potential, 0);
        assert_eq!(disowned.elite, -1);

        let e1 = change_promotion(&owned, svrash, 1, None);
        let sl7 = change_skill_level(&e1, svrash, 7);
        assert_eq!(sl7.skill_level, 7);
        let back_e0 = change_promotion(&sl7, svrash, 0, None);
        assert!(back_e0.skill_level <= 4);

        let maxed_lv = change_level(&owned, svrash, 999);
        assert_eq!(maxed_lv.level, 50);

        let mut e2 = change_promotion(&owned, svrash, 2, None);
        e2 = change_skill_level(&e2, svrash, 7);
        let m3 = change_mastery(&e2, svrash, 0, 3);
        assert_eq!(m3.masteries[0], 3);
    }

    #[test]
    fn storage_normalization_and_roundtrip() {
        let def = create_default_state();
        assert_eq!(def.version, SAVE_VERSION);
        let json = serialize_save(&def).expect("serialize default");
        let parsed = parse_save(&json).expect("roundtrip default");
        assert_eq!(parsed, def);

        assert!(normalize_state(&json!("not object")).is_err());
        assert!(normalize_state(&json!({ "version": 999, "roster": {} })).is_err());

        let legacy = json!({
            "version": 1,
            "roster": {
                "char_172_svrash": { "elite": 2, "level": 90, "masteries": [3, 3, 3] }
            },
            "goals": [
                { "id": "g1", "opId": "char_172_svrash", "kind": "elite", "toElite": 2 },
                { "id": "g2", "opId": "char_172_svrash", "kind": "mastery", "skillIndex": 0, "toMastery": 3 },
                { "id": "g3", "opId": "char_172_svrash", "elite": 2, "masteries": { "0": 3, "bad": 2 } },
                { "id": "empty", "opId": "char_172_svrash" }
            ],
            "depot": { "30012": 42.7, "30013": 0, "30014": -1 }
        });
        let norm = normalize_state(&legacy).expect("legacy normalize");
        assert_eq!(norm.goals.len(), 3);
        assert_eq!(norm.goals[0].elite, Some(2));
        assert_eq!(norm.goals[1].masteries.as_ref().unwrap().get("0"), Some(&3));
        assert_eq!(norm.goals[2].masteries.as_ref().unwrap().len(), 1);
        assert_eq!(norm.depot.get("30012"), Some(&42));
        assert!(!norm.depot.contains_key("30013"));
    }

    #[test]
    fn battle_records_greedy_conversion() {
        let mut depot = Depot::new();
        depot.insert("2004".to_string(), 10);
        let needs = battle_record_plan(25_000, &depot);
        // 10 * 2000 = 20000 from stock; remaining 5000 needs 3 * 2000 = 6000
        assert_eq!(needs[0].id, "2004");
        assert_eq!(needs[0].have, 0);
        assert_eq!(needs[0].need, 3);
    }

    #[test]
    fn import_mapping_handles_roster_training_and_depot() {
        use super::import::{GameUserData, ImportOptions, map_imported_account};
        let data = test_data();
        let def = create_default_state();
        let user: GameUserData = serde_json::from_value(json!({
            "status": {
                "nickName": "DoctorTest",
                "uid": "123456",
                "level": 120,
                "gold": 500000,
                "secretary": "char_172_svrash",
                "registerTs": 1609459200
            },
            "troop": {
                "chars": {
                    "1": {
                        "instId": 1,
                        "charId": "char_172_svrash",
                        "potentialRank": 5,
                        "mainSkillLvl": 7,
                        "level": 90,
                        "evolvePhase": 2,
                        "skills": [
                            { "skillId": "skchr_svrash_1", "specializeLevel": 2 },
                            { "skillId": "skchr_svrash_2", "specializeLevel": 0 },
                            { "skillId": "skchr_svrash_3", "specializeLevel": 3 }
                        ]
                    }
                }
            },
            "inventory": {
                "30014": 12,
                "not_an_item": 99
            },
            "building": {
                "rooms": {
                    "TRAINING": {
                        "slot_1": {
                            "trainee": { "charInstId": 1, "targetSkill": 0, "state": 1 }
                        }
                    }
                }
            }
        }))
        .expect("parse mock syncData");

        let res = map_imported_account(
            &user,
            &data,
            &def.roster,
            &def.profile,
            ImportOptions::default(),
        );
        let sv = &res.roster["char_172_svrash"];
        assert_eq!(sv.potential, 6);
        assert_eq!(sv.elite, 2);
        assert_eq!(sv.level, 90);
        assert_eq!(sv.masteries, vec![3, 0, 3]); // +1 from Training Room!
        assert_eq!(res.depot.get(LMD_ID), Some(&500_000));
        assert_eq!(res.depot.get("30014"), Some(&12));
        assert!(!res.depot.contains_key("not_an_item"));
        assert_eq!(res.profile.name, "DoctorTest");
        assert_eq!(res.profile.onboard, "2021-01-01");

        // Idle training slot sends -1 sentinels for charInstId and targetSkill.
        let idle_user: GameUserData = serde_json::from_value(json!({
            "status": { "nickName": "IdleDoc", "level": 120 },
            "troop": { "chars": {} },
            "building": {
                "rooms": {
                    "TRAINING": {
                        "slot_1": {
                            "trainee": { "charInstId": -1, "targetSkill": -1, "state": 0 }
                        }
                    }
                }
            }
        }))
        .expect("parse idle training room -1 sentinels");
        let idle_res = map_imported_account(
            &idle_user,
            &data,
            &def.roster,
            &def.profile,
            ImportOptions::default(),
        );
        assert_eq!(idle_res.profile.name, "IdleDoc");
    }

    #[test]
    fn atomic_save_creates_backup_and_recovers() {
        let dir = std::env::temp_dir().join(format!("zoot_test_{}", std::process::id()));
        let save_path = dir.join("zoot_state.json");
        let prefs_path = dir.join("zoot_prefs.json");

        let mut st = create_default_state();
        st.profile.name = "FirstSave".to_string();
        save_to_path(&save_path, &st).expect("first save");

        st.profile.name = "SecondSave".to_string();
        save_to_path(&save_path, &st).expect("second save creates backup of first");

        assert!(backup_path_for(&save_path).is_file());
        let (loaded, recovered) = load_save_with_backup(&save_path).expect("load primary");
        assert!(!recovered);
        assert_eq!(loaded.profile.name, "SecondSave");

        // Corrupt primary and ensure backup recovery works
        std::fs::write(&save_path, "{ bad json").expect("corrupt primary");
        let (recovered_st, recovered) = load_save_with_backup(&save_path).expect("recover backup");
        assert!(recovered);
        assert_eq!(recovered_st.profile.name, "FirstSave");

        let prefs = DesktopPrefs {
            theme: "light".to_string(),
            last_tab: "planner".to_string(),
            custom_save_path: Some(save_path.to_string_lossy().to_string()),
            hide_cn_only: true,
            roster_sort: "level".to_string(),
            material_tab: "all".to_string(),
            only_missing: true,
            sidebar_collapsed: true,
            auto_check_updates: false,
        };
        save_prefs(&prefs_path, &prefs).expect("save prefs");
        let loaded_prefs = load_prefs(&prefs_path);
        assert_eq!(loaded_prefs, prefs);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn supabase_env_parsing_and_pkce() {
        use super::cloud::{format_iso8601_utc, parse_env_text, pkce_pair};
        let (u, k) = parse_env_text(
            "# comment\nVITE_SUPABASE_URL=\"https://abc.supabase.co\"\nVITE_SUPABASE_ANON_KEY=pk_test_123\n",
        );
        assert_eq!(u.as_deref(), Some("https://abc.supabase.co"));
        assert_eq!(k.as_deref(), Some("pk_test_123"));

        let (v, c) = pkce_pair();
        assert!(v.len() >= 43);
        assert!(!c.contains('='));
        assert_eq!(
            format_iso8601_utc(1_609_459_200),
            "2021-01-01T00:00:00.000Z"
        );
    }

    #[test]
    fn oauth_redirect_parsing() {
        use super::cloud::{OAuthCallbackPayload, parse_oauth_redirect};

        assert_eq!(
            parse_oauth_redirect("zoot://auth/callback?code=deeplink_123").unwrap(),
            OAuthCallbackPayload::Code("deeplink_123".into())
        );
        assert_eq!(
            parse_oauth_redirect("zoot://auth/callback#access_token=dl_at&refresh_token=dl_rt")
                .unwrap(),
            OAuthCallbackPayload::Implicit {
                access_token: "dl_at".into(),
                refresh_token: "dl_rt".into(),
            }
        );
        assert_eq!(
            parse_oauth_redirect("https://zoot-arknights.onrender.com/?code=pkce_12345").unwrap(),
            OAuthCallbackPayload::Code("pkce_12345".into())
        );
        assert_eq!(
            parse_oauth_redirect("http://localhost:5173/?code=abc#").unwrap(),
            OAuthCallbackPayload::Code("abc".into())
        );
        assert_eq!(
            parse_oauth_redirect("/?code=rel_code").unwrap(),
            OAuthCallbackPayload::Code("rel_code".into())
        );
        assert_eq!(
            parse_oauth_redirect("bare_auth_code_99").unwrap(),
            OAuthCallbackPayload::Code("bare_auth_code_99".into())
        );
        assert_eq!(
            parse_oauth_redirect(
                "http://localhost:5173/#access_token=tok_a&refresh_token=tok_r&token_type=bearer"
            )
            .unwrap(),
            OAuthCallbackPayload::Implicit {
                access_token: "tok_a".into(),
                refresh_token: "tok_r".into(),
            }
        );
        let err = parse_oauth_redirect(
            "http://localhost:5173/?error=access_denied&error_description=User+cancelled",
        )
        .unwrap_err()
        .to_string();
        assert!(err.contains("User cancelled"));
    }
}
