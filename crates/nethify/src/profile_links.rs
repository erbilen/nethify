//! Only profile links can enter the app through the OS. Other Spotify links
//! still belong to the browser or the user's chosen player.
use crate::{user_data, Route};
use std::{fs, io, path::Path, time::{Duration, Instant}};
use uuid::Uuid;

const INBOX: &str = "pending-profile";
const MAX_LINK: usize = 2048;

pub fn parse(raw: &str) -> Option<Route> {
    if raw.len() > MAX_LINK {
        return None;
    }
    let path = raw.split(['?', '#']).next()?.trim_end_matches('/');
    let id = if let Some(url) = path.strip_prefix("https://open.spotify.com/") {
        let url = if url.starts_with("intl-") { url.split_once('/')?.1 } else { url };
        url.strip_prefix("user/")?
    } else {
        path.strip_prefix("nethify://user/").or_else(|| path.strip_prefix("spotify:user:"))?
    };
    if id.contains(['/', ':']) {
        return None;
    }
    Route::link(&format!("spotify:user:{id}"))
}

pub fn url(username: &str, native: bool) -> String {
    let base = if native { "nethify://user/" } else { "https://open.spotify.com/user/" };
    let id = username.strip_prefix("spotify:user:").unwrap_or(username);
    format!("{base}{}", nethify_core::spclient::encode_segment(id))
}

// A second launch has no UI of its own. Publish a complete URI atomically
// in the same per-user directory as the instance lock. Latest click wins.
fn send(dir: &Path, uri: &str) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    let tmp = dir.join(format!("profile-{}.tmp", Uuid::new_v4()));
    fs::write(&tmp, uri)?;
    let result = fs::rename(&tmp, dir.join(INBOX));
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}

fn receive(dir: &Path) -> Option<Route> {
    let path = dir.join(INBOX);
    if !path.is_file() {
        return None;
    }
    let claim = dir.join(format!("profile-{}.read", Uuid::new_v4()));
    fs::rename(path, &claim).ok()?;
    let result = fs::metadata(&claim).ok()
        .filter(|m| m.len() <= MAX_LINK as u64 && m.modified().ok().and_then(|t| t.elapsed().ok())
            .is_some_and(|age| age < Duration::from_secs(60)))
        .and_then(|_| fs::read_to_string(&claim).ok())
        .and_then(|uri| parse(&uri));
    let _ = fs::remove_file(claim);
    result
}

#[derive(Default)]
pub struct Pending {
    route: Option<Route>,
    last_check: Option<Instant>,
}

impl Pending {
    pub fn from_args() -> Self {
        let mut args = std::env::args_os().skip(1);
        let mut arg = args.next();
        if arg.as_deref() == Some("--open-profile".as_ref()) {
            arg = args.next();
        }
        let route = arg.as_deref().and_then(|s| s.to_str()).and_then(parse);
        Self { route, last_check: None }
    }

    pub fn forward(self) -> io::Result<()> {
        if let Some(Route::User(uri)) = self.route {
            send(&user_data::data_dir(), &uri)?;
        }
        Ok(())
    }

    // Hold the route in memory until sign-in completes.
    pub fn poll(&mut self, signed_in: bool) -> Option<Route> {
        if self.last_check.is_none_or(|at| at.elapsed() >= Duration::from_millis(400)) {
            self.last_check = Some(Instant::now());
            if let Some(route) = receive(&user_data::data_dir()) {
                self.route = Some(route);
            }
        }
        if signed_in { self.route.take() } else { None }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_profile_links_enter_the_player() {
        let user = Some(Route::User("spotify:user:Çağrı.1".into()));
        for native in [false, true] {
            let link = url("spotify:user:Çağrı.1", native);
            assert_eq!(parse(&link), user);
            assert_eq!(Route::link(&link), user);
        }
        assert_eq!(parse("https://open.spotify.com/intl-tr/user/Çağrı.1/?si=xyz#test"), user);
        for bad in ["nethify://user/", "nethify://user/a%2fb", "nethify://user/..",
                    "nethify://user/a/playlist/b", "spotify:user:a:folder:b", "spotify:track:a",
                    "https://open.spotify.com.evil/user/a", "nethify://user/%5C", "nethify://user/%00"] {
            assert_eq!(parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_second_launch_delivers_the_last_profile_once() {
        let dir = std::env::temp_dir().join(Uuid::new_v4().to_string());
        send(&dir, "spotify:user:one").unwrap();
        send(&dir, "spotify:user:two").unwrap();
        assert_eq!(receive(&dir), Some(Route::User("spotify:user:two".into())));
        assert_eq!(receive(&dir), None);
        send(&dir, "--uninstall").unwrap();
        assert_eq!(receive(&dir), None);
        fs::remove_dir(dir).unwrap();
    }
}
