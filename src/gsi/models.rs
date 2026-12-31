use serde::Deserialize;
#[derive(Deserialize)]
pub struct Event<'a> {
    #[serde(borrow)]
    pub event_type: &'a str,
    pub game_time: Option<i64>,
}
#[derive(Deserialize)]
pub struct Marker<'a> {
    #[serde(borrow)]
    pub unitname: &'a str,
    pub xpos: Option<f64>,
    pub ypos: Option<f64>,
}
