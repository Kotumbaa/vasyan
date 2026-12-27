use super::VasyanApp;
use crate::runtime;
use gpui::Context;

use vasyan_core::{storage, catalog_search};

impl VasyanApp {
    pub fn change_searches(&mut self, query: Option<&str>, add: bool, cx: &mut Context<Self>) {
        if let Some(q) = query {
            let key = q.to_lowercase();
            self.recent_queries.retain(|v| v.to_lowercase() != key);
            if add {
                self.recent_queries.insert(0, q.to_owned());
                self.recent_queries.truncate(12);
            }
        } else {
            self.recent_queries.clear();
        }
        if let Some(uid) = &self.search_owner {
            storage::save_searches(uid, &self.recent_queries);
        }
        cx.notify();
    }

    pub fn submit_search(&mut self, cx: &mut Context<Self>) {
        let query = self.search_input.read(cx).value.clone();
        self.submit_search_query(query, cx);
    }

    pub fn submit_search_query(&mut self, raw_query: String, cx: &mut Context<Self>) {
        self.start_search(raw_query, true, cx);
    }

    pub fn update_search_query(&mut self, raw_query: String, cx: &mut Context<Self>) {
        self.start_search(raw_query, false, cx);
    }

    fn start_search(&mut self, raw_query: String, submitted: bool, cx: &mut Context<Self>) {
        let query = raw_query.trim().to_owned();
        self.search_task = None;
        self.search_generation = self.search_generation.wrapping_add(1);
        let generation = self.search_generation;
        self.search_results.clear();
        self.search_artists.clear();
        self.search_albums.clear();
        self.search_error = None;
        self.search_scroll.reset();
        self.show_queries = query.is_empty();
        self.search_loading = !query.is_empty();
        self.search_direct = query.contains("://") || query.starts_with("spotify:")
            || ["youtu.be/", "youtube.com/", "soundcloud.com/", "open.spotify.com/"]
                .iter().any(|host| query.contains(host));
        cx.notify();
        if query.is_empty() { return; }
        if submitted && !self.search_direct && query.len() <= 512 && !query.contains('/') {
            self.change_searches(Some(&query), true, cx);
        }

        let api = self.api.clone();
        let direct = self.search_direct;
        let debounce = (!submitted).then(|| cx.background_executor().timer(std::time::Duration::from_millis(250)));
        self.search_task = Some(cx.spawn(async move |this, cx| {
            if let Some(timer) = debounce { timer.await; }
            let original = query.clone();
            let client = api.clone();
            let mut res = runtime::run_search_request(async move { client.search_catalog(&original).await }).await;
            if !direct {
                if let Ok(bundle) = &res {
                    if let Some(other) = catalog_search::alternative(&query).filter(|_| !catalog_search::relevant(bundle, &query)) {
                        let current = this.update(cx, |app, cx| {
                            if generation != app.search_generation { return false; }
                            app.search_results = bundle.tracks.clone();
                            app.search_artists = bundle.artists.clone();
                            app.search_albums = bundle.albums.clone();
                            cx.notify();
                            true
                        }).unwrap_or(false);
                        if !current { return; }
                        let extra = runtime::run_search_request(async move { api.search_catalog(&other).await }).await.unwrap_or_default();
                        res = res.map(|b| catalog_search::combine(b, extra, &query));
                    }
                }
            }
            let _ = this.update(cx, |app, cx| {
                if generation != app.search_generation { return; }
                app.search_loading = false;
                match res {
                    Ok(bundle) => {
                        app.search_scroll.reset();
                        app.search_results = bundle.tracks;
                        app.search_artists = bundle.artists;
                        app.search_albums = bundle.albums;
                        app.enqueue_missing_covers(cx);
                    }
                    Err(e) => app.search_error = Some(e),
                }
                cx.notify();
            });
        }));
    }

}
