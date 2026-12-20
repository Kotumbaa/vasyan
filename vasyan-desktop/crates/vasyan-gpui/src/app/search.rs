use super::VasyanApp;
use crate::runtime;
use gpui::Context;

impl VasyanApp {    pub fn submit_search(&mut self, cx: &mut Context<Self>) {
        let query = self.search_input.read(cx).value.clone();
        self.submit_search_query(query, cx);
    }

    pub fn submit_search_query(&mut self, raw_query: String, cx: &mut Context<Self>) {
        let query = raw_query.trim().to_string();
        if query.is_empty() {
            return;
        }
        self.search_generation = self.search_generation.wrapping_add(1);
        let generation = self.search_generation;
        self.search_loading = true;
        self.search_direct = query.contains("://") || query.starts_with("spotify:")
            || ["youtu.be/", "youtube.com/", "soundcloud.com/", "open.spotify.com/"]
                .iter().any(|host| query.contains(host));
        self.search_error = None;
        cx.notify();

        let api = self.api.clone();
        cx.spawn(async move |this, cx| {
            let res = runtime::run_tokio(async move { api.search_catalog(&query).await }).await;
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
        })
        .detach();
    }

}
