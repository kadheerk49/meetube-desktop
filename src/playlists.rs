//! The account's own playlists: what they are called, what is in them, and changing that.

use serde_json::{Value, json};

use crate::yt::{Yt, str_at, text, walk};

/// A playlist the account can put things into.
#[derive(Clone, Debug, PartialEq)]
pub struct Own {
    pub id: String,
    pub title: String,
    /// All that was asked about is in it.
    pub has: bool,
}

fn own(r: &Value) -> Vec<Own> {
    let mut out: Vec<Own> = Vec::new();
    walk(r, &mut |k, v| {
        if k == "playlistAddToOptionRenderer" && !out.iter().any(|o| v["playlistId"] == o.id.as_str()) {
            out.push(Own { id: str_at(&v["playlistId"]), title: text(&v["title"]), has: v["containsSelectedVideos"] == "ALL" });
        }
    });
    out.retain(|o| !o.id.is_empty() && !o.title.is_empty());
    out
}

/// YouTube answers a change it didn't make with a status, not an error.
fn done(r: &Value) -> anyhow::Result<()> {
    anyhow::ensure!(r["status"].as_str().is_none_or(|s| s.contains("SUCCEEDED")), "YouTube didn't change the playlist");
    Ok(())
}

/// A title as YouTube takes it.
fn plain(title: &str) -> String {
    title.replace(['<', '>'], "").trim().chars().take(150).collect()
}

impl Yt {
    /// The account's playlists, Watch later first, and which of them `ids` are in.
    pub async fn own_playlists(&self, ids: &[String]) -> anyhow::Result<Vec<Own>> {
        let body = json!({"videoIds": ids, "excludeWatchLater": false});
        let lists = own(&self.change_with("playlist/get_add_to_playlist", body.clone()).await?);
        if !lists.is_empty() {
            return Ok(lists);
        }
        Ok(own(&self.music_in(crate::lang::hl(), "playlist/get_add_to_playlist", body).await?))
    }

    /// `ids` into the playlist, or out of it.
    pub async fn put(&self, list: &str, ids: &[String], on: bool) -> anyhow::Result<()> {
        let actions: Vec<_> = ids
            .iter()
            .map(|id| if on { json!({"action": "ACTION_ADD_VIDEO", "addedVideoId": id, "dedupeOption": "DEDUPE_OPTION_SKIP"}) } else { json!({"action": "ACTION_REMOVE_VIDEO_BY_VIDEO_ID", "removedVideoId": id}) })
            .collect();
        done(&self.change_with("browse/edit_playlist", json!({"playlistId": list, "actions": actions})).await?)
    }

    /// A new private playlist with `ids` in it.
    pub async fn create_playlist(&self, title: &str, ids: &[String]) -> anyhow::Result<()> {
        let r = self.change_with("playlist/create", json!({"title": plain(title), "privacyStatus": "PRIVATE", "videoIds": ids})).await?;
        anyhow::ensure!(r["playlistId"].is_string(), "YouTube didn't make the playlist");
        Ok(())
    }

    pub async fn rename_playlist(&self, list: &str, title: &str) -> anyhow::Result<()> {
        done(&self.change_with("browse/edit_playlist", json!({"playlistId": list, "actions": [{"action": "ACTION_SET_PLAYLIST_NAME", "playlistName": plain(title)}]})).await?)
    }

    pub async fn delete_playlist(&self, list: &str) -> anyhow::Result<()> {
        self.change_with("playlist/delete", json!({"playlistId": list})).await.map(drop)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn playlists_are_read_once_each_and_a_refusal_is_an_error() {
        let one = |id: &str, title: &str, has: &str| json!({"playlistAddToOptionRenderer": {"playlistId": id, "title": {"simpleText": title}, "containsSelectedVideos": has}});
        let r = json!({"contents": [{"addToPlaylistRenderer": {"playlists": [one("WL", "Watch later", "NONE"), one("PL1", "Mine", "ALL"), one("PL1", "Mine", "ALL")]}}]});
        let got = own(&r);
        assert_eq!(got.iter().map(|o| (o.id.as_str(), o.has)).collect::<Vec<_>>(), [("WL", false), ("PL1", true)]);
        assert!(done(&json!({"status": "STATUS_SUCCEEDED"})).is_ok() && done(&json!({})).is_ok() && done(&json!({"status": "STATUS_FAILED"})).is_err());
        assert_eq!(plain(" <b>Mine "), "bMine");
    }
}
