use crate::{builds, eg, settings};
use std::collections::HashMap;
use std::sync::mpsc::{Receiver, Sender, channel};
type Loaded = (String, eg::ColorImage);
pub struct Icons {
    loaded: HashMap<String, Option<eg::TextureHandle>>,
    request: Sender<String>,
    receive: Receiver<Loaded>,
}
impl Default for Icons {
    fn default() -> Self {
        let (request, jobs) = channel::<String>();
        let (tx, receive) = channel();
        let jobs = std::sync::Arc::new(std::sync::Mutex::new(jobs));
        for _ in 0..4 {
            let jobs = jobs.clone();
            let tx = tx.clone();
            std::thread::spawn(move || {
                loop {
                    let Ok(key) = jobs.lock().unwrap().recv() else {
                        break;
                    };
                    if let Some(img) = fetch(&key) {
                        let _ = tx.send((key, img));
                    }
                }
            });
        }
        Self {
            loaded: HashMap::new(),
            request,
            receive,
        }
    }
}
fn fetch(key: &str) -> Option<eg::ColorImage> {
    let file = settings::path()
        .with_file_name("icons")
        .join(format!("{key}.png"));
    let bytes = std::fs::read(&file).ok().or_else(|| {
        let url = format!(
            "https://cdn.cloudflare.steamstatic.com/apps/dota2/images/dota_react/{key}.png"
        );
        let data = crate::providers::CLIENT
            .get(url)
            .send()
            .ok()?
            .error_for_status()
            .ok()?
            .bytes()
            .ok()?;
        let _ = std::fs::create_dir_all(file.parent()?);
        let _ = std::fs::write(file, &data);
        Some(data.to_vec())
    })?;
    let img = image::load_from_memory(&bytes)
        .ok()?
        .thumbnail(88, 52)
        .into_rgba8();
    Some(eg::ColorImage::from_rgba_unmultiplied(
        [img.width() as _, img.height() as _],
        &img,
    ))
}
impl Icons {
    pub fn show(&mut self, u: &mut eg::Ui, name: &str, hero: bool) {
        while let Ok((k, img)) = self.receive.try_recv() {
            let tex = u.ctx().load_texture(&k, img, Default::default());
            self.loaded.insert(k, Some(tex));
        }
        let key = if hero {
            builds::HEROES
                .as_object()
                .unwrap()
                .iter()
                .find(|(_, v)| v[1].as_str().is_some_and(|s| s.eq_ignore_ascii_case(name)))
                .map(|(k, _)| format!("heroes/{}", k.trim_start_matches("npc_dota_hero_")))
        } else {
            builds::key(name).map(|k| format!("items/{k}"))
        };
        if let Some(k) = key {
            let tx = &self.request;
            if let Some(tex) = self.loaded.entry(k.clone()).or_insert_with(|| {
                let _ = tx.send(k);
                None
            }) {
                u.image((tex.id(), eg::vec2(if hero { 36. } else { 29. }, 21.)))
                    .on_hover_text(name);
                return;
            }
        }
        u.small(name.chars().take(3).collect::<String>())
            .on_hover_text(name);
    }
    pub fn item_line(&mut self, u: &mut eg::Ui, text: &str) {
        if crate::ui::persian::show(u, text) {
            return;
        }
        u.horizontal_wrapped(|u| {
            let mut rest = text;
            while !rest.is_empty() {
                let found = builds::CATALOG
                    .as_object()
                    .unwrap()
                    .values()
                    .filter_map(|v| v[0].as_str())
                    .filter(|n| n.len() > 3 && !n.starts_with("Recipe"))
                    .filter_map(|n| rest.find(n).map(|i| (i, n)))
                    .filter(|(i, n)| {
                        rest[..*i]
                            .chars()
                            .next_back()
                            .is_none_or(|c| !c.is_alphanumeric())
                            && rest[*i + n.len()..]
                                .chars()
                                .next()
                                .is_none_or(|c| !c.is_alphanumeric())
                    })
                    .min_by_key(|(i, n)| (*i, std::cmp::Reverse(n.len())));
                let Some((i, n)) = found else {
                    u.label(rest);
                    break;
                };
                if i > 0 {
                    u.label(rest[..i].trim());
                }
                self.show(u, n, false);
                u.label(n);
                rest = &rest[i + n.len()..];
            }
        });
    }
}
