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
    db.execute_batch("CREATE TABLE IF NOT EXISTS drafts(game TEXT PRIMARY KEY,lineup TEXT);CREATE TABLE IF NOT EXISTS samples(game TEXT, hero TEXT,role TEXT,minute INTEGER,lh INTEGER,gpm INTEGER,xpm INTEGER,deaths INTEGER,score INTEGER,PRIMARY KEY(game,hero,minute));")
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
