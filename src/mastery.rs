use crate::{V, draft, live, storage::Stats};
use rusqlite::{Connection, Result, params};

pub fn schema(db: &Connection) -> Result<()> {
    db.execute_batch("CREATE TABLE IF NOT EXISTS outcomes(game TEXT PRIMARY KEY, won INTEGER);
 CREATE TABLE IF NOT EXISTS timings(game TEXT, hero TEXT, item TEXT, seconds INTEGER, PRIMARY KEY(game,hero,item));
 CREATE TABLE IF NOT EXISTS falls(game TEXT,hero TEXT,seconds INTEGER,ready TEXT,disabled INTEGER,PRIMARY KEY(game,hero,seconds));
 CREATE INDEX IF NOT EXISTS pace ON samples(hero,role,minute);")
}
pub fn history(db: &Connection, p: &mut draft::Pools) -> Result<()> {
    let mut q=db.prepare("SELECT hero,count(*),coalesce(sum(won),0),count(won) FROM (SELECT DISTINCT hero,game FROM samples) LEFT JOIN outcomes USING(game) GROUP BY hero")?;
    p.history = q
        .query_map([], |r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?, r.get(3)?))))?
        .collect::<Result<_>>()?;
    Ok(())
}
pub fn outcome(db: &Connection, id: &str, v: &V) -> Result<bool> {
    if let Some((side, winner)) = live::team(&v["player"]["team_name"])
        .or_else(|| live::team(&v["player"]["team"]))
        .zip(live::team(&v["map"]["win_team"]))
    {
        db.execute(
            "INSERT OR REPLACE INTO outcomes VALUES(?,?)",
            params![id, side == winner],
        )?;
        return Ok(true);
    }
    Ok(false)
}
pub fn summary(db: &Connection, hero: &str, role: &str, id: &str) -> Result<String> {
    let (game,m,s)=db.query_row("SELECT game,minute,lh,gpm,xpm,deaths FROM samples WHERE hero=?1 AND role=?2 ORDER BY game=?3 DESC,rowid DESC LIMIT 1",params![hero,role,id],|r|Ok((r.get::<_,String>(0)?,r.get::<_,i64>(1)?,Stats{lh:r.get(2)?,gpm:r.get(3)?,xpm:r.get(4)?,deaths:r.get(5)?,..Default::default()})))?;
    let args = params![hero, role, game, m];
    let (avg,n)=db.query_row("SELECT avg(lh),avg(gpm),avg(xpm),avg(deaths),count(*) FROM samples WHERE hero=?1 AND role=?2 AND game<>?3 AND minute=?4",args,|r|Ok(([0,1,2,3].map(|i|r.get::<_,f64>(i).unwrap_or_default()),r.get::<_,i64>(4)?)))?;
    let mut out = format!("{hero} · {role} · last sample {m}m\n");
    let pace:String=db.query_row("SELECT printf('LH averages · 10m %s / 20m %s',coalesce(round(avg(case when minute=10 then lh end),1),'—'),coalesce(round(avg(case when minute=20 then lh end),1),'—')) FROM samples WHERE hero=? AND role=?", [hero,role],|r|r.get(0))?;
    out += &format!("{pace}\n");
    let trend:String=db.query_row("SELECT coalesce(group_concat(lh,' ← '),'—') FROM (SELECT lh FROM samples WHERE hero=? AND role=? AND minute=10 ORDER BY rowid DESC LIMIT 5)",[hero,role],|r|r.get(0))?;
    out += &format!("Last hits at 10m · newest first · {trend}\n");
    let mut focus = vec![];
    let mut scores = vec![];
    for (i, (label, val)) in [
        ("LH", s.lh),
        ("GPM", s.gpm),
        ("XPM", s.xpm),
        ("Deaths", s.deaths),
    ]
    .into_iter()
    .enumerate()
    {
        out += &format!("{label} {val}  ");
        if n > 0 {
            let delta = val as f64 - avg[i];
            out += &format!("({delta:+.1})  ");
            scores.push((
                delta / avg[i].max(1.) * if i == 3 { -1. } else { 1. },
                label,
                i,
            ));
        }
    }
    scores.sort_by(|x, y| x.0.total_cmp(&y.0));
    if let Some(best) = scores.last() {
        out += &format!(
            "\nVs {n} prior games at {m}m · strongest relative metric {}",
            best.1
        )
    }
    let (ready,disabled,repeat):(i64,i64,i64)=db.query_row("SELECT count(CASE WHEN game=?1 AND ready<>'' THEN 1 END),count(CASE WHEN game=?1 AND disabled THEN 1 END),count(DISTINCT CASE WHEN ready<>'' THEN game END) FROM falls WHERE hero=?2",params![game,hero],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?)))?;
    out += &format!(
        "\nDeaths near ready items {ready} · near disables {disabled} · ready items across {repeat} games"
    );
    if ready > 0 {
        focus.push("Before each fight, identify one defensive active and its trigger".to_string())
    }
    if disabled > 0 {
        focus.push("Wait for the first enemy disable before committing".into())
    }
    let mut q=db.prepare("SELECT item,avg(seconds),max(CASE WHEN game=?1 THEN seconds END),avg(CASE WHEN game<>?1 THEN seconds END),sum(won),count(won) FROM timings LEFT JOIN outcomes USING(game) WHERE hero=?2 GROUP BY item ORDER BY count(*) DESC,item")?;
    let mut rows = q.query(params![game, hero])?;
    let mut best = None;
    let mut timings = vec![];
    while let Some(r) = rows.next()? {
        let item: String = r.get(0)?;
        let mean: f64 = r.get(1)?;
        let wins: i64 = r.get(4).unwrap_or_default();
        let total: i64 = r.get(5)?;
        if total >= 2
            && best
                .as_ref()
                .is_none_or(|(rate, _)| wins as f64 / total as f64 > *rate)
        {
            best = Some((
                wins as f64 / total as f64,
                format!("{item} · {wins}/{total} wins"),
            ))
        }
        let mut line = format!("{item} · typical {}", live::time(mean as i64));
        if let Some(t) = r.get::<_, Option<i64>>(2)? {
            line += &format!(" · observed {}", live::time(t));
            if let Some(prev) = r.get::<_, Option<f64>>(3)?
                && t > prev as i64 + 60
            {
                focus.push(format!(
                    "Plan {item} by {} if still useful ({} late)",
                    live::time(prev as i64),
                    live::time(t - prev as i64)
                ))
            }
        }
        timings.push(line)
    }
    for (score, label, i) in scores {
        if score < 0. {
            focus.push(format!(
                "Target {label} {} {:.0} by {m}m",
                if i == 3 { "≤" } else { "≥" },
                avg[i]
            ))
        }
    }
    if focus.is_empty() {
        focus.push("Check enemy positions before every river crossing".into())
    }
    out += &format!("\nNext match · {}", focus[0]);
    for f in focus.iter().skip(1).take(2) {
        out += &format!("\nReview · {f}")
    }
    if let Some((_, b)) = best {
        out += &format!("\nHighest observed item win rate (2+ results) · {b}")
    }
    if let Ok(build)=db.query_row("WITH pairs AS (
 SELECT a.game,a.item first,b.item second,won FROM timings a JOIN timings b ON a.game=b.game AND a.hero=b.hero AND a.seconds<b.seconds JOIN outcomes ON outcomes.game=a.game WHERE a.hero=?)
 SELECT first||' → '||second||' · '||sum(won)||'/'||count(*)||' wins' FROM pairs GROUP BY first,second HAVING count(*)>=2 ORDER BY avg(won) DESC,count(*) DESC,first,second LIMIT 1",[hero],|r|r.get::<_,String>(0)){
 out+=&format!("\nBest observed item pair · {build}");
 }
    for line in timings {
        out += &format!("\n{line}")
    }
    Ok(out)
}
