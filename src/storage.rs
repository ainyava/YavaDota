use crate::V;
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
#[derive(Default, Clone, Serialize, Deserialize, Debug)]
pub struct Stats {
    pub lh: i64,
    pub gpm: i64,
    pub xpm: i64,
    pub deaths: i64,
    pub assists: i64,
    pub kills: i64,
}
impl Stats {
    pub fn from(v: &V) -> Self {
        let get = |k: &str| v["player"][k].as_i64().unwrap_or_default();
        Self {
            lh: get("last_hits"),
            gpm: get("gpm"),
            xpm: get("xpm"),
            deaths: get("deaths"),
            kills: get("kills"),
            assists: get("assists"),
        }
    }
    pub fn score(&self) -> i64 {
        self.lh + self.assists * 10 + self.kills * 10
    }
}
pub fn open() -> rusqlite::Result<Connection> {
    let path = crate::settings::path().with_file_name("progress.sqlite");
    let _ = std::fs::create_dir_all(path.parent().unwrap());
    let db = Connection::open(path)?;
    schema(&db)?;
    Ok(db)
}
fn schema(db: &Connection) -> rusqlite::Result<()> {
    db.execute_batch("CREATE TABLE IF NOT EXISTS drafts(game TEXT PRIMARY KEY,lineup TEXT);CREATE TABLE IF NOT EXISTS samples(game TEXT, hero TEXT,role TEXT,minute INTEGER,lh INTEGER,gpm INTEGER,xpm INTEGER,deaths INTEGER,score INTEGER,PRIMARY KEY(game,hero,minute));")?;
    crate::mastery::schema(db)
}
pub fn checkpoint(
    db: &Connection,
    id: &str,
    hero: &str,
    role: &str,
    min: i64,
    s: &Stats,
) -> rusqlite::Result<String> {
    db.execute(
        "INSERT OR REPLACE INTO samples VALUES(?,?,?,?,?,?,?,?,?)",
        params![id, hero, role, min, s.lh, s.gpm, s.xpm, s.deaths, s.score()],
    )?;
    let (games,xp):(i64,i64)=db.query_row("SELECT count(*),coalesce(sum(best),0) FROM (SELECT max(score) best FROM samples WHERE hero=? GROUP BY game)",[hero],|r|Ok((r.get(0)?,r.get(1)?)))?;
    let avg:String=db.query_row("SELECT count(*),avg(lh),avg(gpm),avg(xpm),avg(deaths) FROM samples WHERE hero=? AND role=? AND minute=? AND game<>?",params![hero,role,min,id],|r|{
 let n:i64=r.get(0)?;
 if n==0{return Ok("No prior samples at this minute".into())}
 let a=|i:usize|r.get::<_,f64>(i).unwrap_or_default();
 Ok(format!("{n} prior games · LH {:.0} · GPM {:.0} · XPM {:.0} · Deaths {:.1}",a(1),a(2),a(3),a(4)))
 })?;
    Ok(format!(
        "{hero} · {games} games · Level {} · {xp} XP\n{avg}",
        1 + xp / 500
    ))
}
#[test]
fn persistence() {
    let db = Connection::open_in_memory().unwrap();
    schema(&db).unwrap();
    for id in ["a", "a", "b"] {
        let text = checkpoint(
            &db,
            id,
            "Axe",
            "Core",
            10,
            &Stats {
                lh: 55,
                ..Default::default()
            },
        )
        .unwrap();
        if id == "b" {
            assert!(text.contains("2 games"));
            assert!(text.contains("LH 55"))
        }
    }
}

pub fn save_draft(
    db: &Connection,
    id: &str,
    g: &crate::live::Live,
    plan: &crate::panels::Plan,
) -> rusqlite::Result<()> {
    let state = serde_json::json!([g.allies, g.enemies, plan.allies, plan.enemies]);
    db.execute(
        "INSERT OR REPLACE INTO drafts VALUES(?,?)",
        params![id, state.to_string()],
    )?;
    Ok(())
}
pub fn restore_draft(
    db: &Connection,
    id: &str,
    g: &mut crate::live::Live,
    plan: &mut crate::panels::Plan,
) {
    if let Ok(raw) = db.query_row("SELECT lineup FROM drafts WHERE game=?", [id], |r| {
        r.get::<_, String>(0)
    }) && let Ok(x) = serde_json::from_str::<V>(&raw)
    {
        for (i, names) in [(0, &mut g.allies), (1, &mut g.enemies)] {
            names.extend(
                x[i].as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|x| x.as_str().map(str::to_string)),
            );
        }
        for (i, names) in [(2, &mut plan.allies), (3, &mut plan.enemies)] {
            if names.is_empty() {
                *names = x[i].as_str().unwrap_or("").into()
            }
        }
    }
}
#[test]
fn reconnect() {
    let db = Connection::open_in_memory().unwrap();
    schema(&db).unwrap();
    let mut live = crate::live::Live::default();
    live.enemies.insert("Riki".into());
    let mut plan = crate::panels::Plan {
        allies: "Axe".into(),
        ..Default::default()
    };
    save_draft(&db, "game-a", &live, &plan).unwrap();
    live.enemies.clear();
    plan.allies.clear();
    restore_draft(&db, "game-b", &mut live, &mut plan);
    assert!(live.enemies.is_empty());
    restore_draft(&db, "game-a", &mut live, &mut plan);
    assert!(live.enemies.contains("Riki"));
    assert_eq!(plan.allies, "Axe");
}

// save_draft replaces the row whenever a lineup changes, so rowid tracks save order.
pub fn previous_drafts(db: &Connection, current: &str) -> rusqlite::Result<Vec<V>> {
    let mut stmt = db.prepare("SELECT lineup FROM drafts WHERE game <> ? ORDER BY rowid DESC")?;
    let mut history = Vec::new();
    let mut rows = stmt.query([current])?;
    while let Some(row) = rows.next()? {
        let Ok(raw) = row.get::<_, String>(0) else {
            continue;
        };
        let Ok((allies, enemies, manual_a, manual_e)) =
            serde_json::from_str::<(Vec<String>, Vec<String>, String, String)>(&raw)
        else {
            continue;
        };
        let merge = |observed: Vec<String>, manual: &str| {
            let mut picks = Vec::<String>::new();
            for name in observed
                .iter()
                .map(String::as_str)
                .chain(manual.split(','))
                .map(str::trim)
            {
                if !name.is_empty() && !picks.iter().any(|p| p.eq_ignore_ascii_case(name)) {
                    picks.push(name.chars().take(48).collect());
                    if picks.len() == 5 {
                        break;
                    }
                }
            }
            picks
        };
        let allies = merge(allies, &manual_a);
        let enemies = merge(enemies, &manual_e);
        if allies.is_empty() && enemies.is_empty() {
            continue;
        }
        history.push(serde_json::json!({"allies":allies,"enemies":enemies}));
        if history.len() == 5 {
            break;
        }
    }
    Ok(history)
}

#[test]
fn coach_draft_history() {
    let db = Connection::open_in_memory().unwrap();
    schema(&db).unwrap();
    let mut game = crate::live::Live::default();
    let mut plan = crate::panels::Plan::default();
    for i in 0..7 {
        plan.enemies = format!("Hero {i}");
        save_draft(&db, &i.to_string(), &game, &plan).unwrap();
    }
    game.allies.insert("Axe".into());
    plan.allies = "axe, Lina".into();
    save_draft(&db, "private-id", &game, &plan).unwrap();
    save_draft(&db, "empty", &Default::default(), &Default::default()).unwrap();
    db.execute("INSERT INTO drafts VALUES('bad','oops')", [])
        .unwrap();
    let history = previous_drafts(&db, "6").unwrap();
    assert_eq!(history.len(), 5);
    assert_eq!(
        history[0],
        serde_json::json!({"allies":["Axe","Lina"],"enemies":["Hero 6"]})
    );
    assert_eq!(history[1]["enemies"][0], "Hero 5");
    assert_eq!(history[4]["enemies"][0], "Hero 2");
}

#[test]
fn report_uses_known_outcomes_and_role_baselines() {
    let db = Connection::open_in_memory().unwrap();
    schema(&db).unwrap();
    for (game, lh) in [("a", 45), ("b", 60)] {
        checkpoint(
            &db,
            game,
            "Axe",
            "Core",
            10,
            &Stats {
                lh,
                ..Default::default()
            },
        )
        .unwrap();
    }
    assert!(!crate::mastery::outcome(&db, "a", &V::Null).unwrap());
    assert!(
        crate::mastery::outcome(
            &db,
            "b",
            &serde_json::json!({"map":{"win_team":"dire"},"player":{"team_name":"dire"}})
        )
        .unwrap()
    );
    let mut pools = crate::draft::Pools::default();
    crate::mastery::history(&db, &mut pools).unwrap();
    assert_eq!(pools.history["Axe"], (2, 1, 1));
    let report = crate::mastery::summary(&db, "Axe", "Core", "b").unwrap();
    assert!(report.contains("LH 60  (+15.0)"));
}
