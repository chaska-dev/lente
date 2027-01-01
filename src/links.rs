//! Where a link that asks for a new window goes: an account, the browser of the computer, or a
//! window of its own.

use url::Url;

use crate::config::Account;

/// Sites that first send links to a page of their own, and the parameter with the real one.
const REDIRECTS: [(&str, &str, &str); 12] = [
    ("l.instagram.com", "/", "u"),
    ("l.facebook.com", "/l.php", "u"),
    ("lm.facebook.com", "/l.php", "u"),
    ("l.threads.com", "/", "u"),
    ("www.youtube.com", "/redirect", "q"),
    ("www.google.com", "/url", "q"),
    ("www.google.com", "/url", "url"),
    ("www.linkedin.com", "/redir/redirect", "url"),
    ("www.linkedin.com", "/safety/go", "url"),
    ("www.tiktok.com", "/link/v2", "target"),
    ("out.reddit.com", "/", "url"),
    (".safelinks.protection.outlook.com", "/", "url"),
];

/// Other addresses of a site.
const ALIASES: [(&str, &str); 15] = [
    ("twitter.com", "x.com"),
    ("instagr.am", "instagram.com"),
    ("fb.com", "facebook.com"),
    ("fb.me", "facebook.com"),
    ("fb.watch", "facebook.com"),
    ("youtu.be", "youtube.com"),
    ("wa.me", "whatsapp.com"),
    ("api.whatsapp.com", "whatsapp.com"),
    ("chat.whatsapp.com", "whatsapp.com"),
    ("t.me", "telegram.org"),
    ("discord.gg", "discord.com"),
    ("vm.tiktok.com", "tiktok.com"),
    ("vt.tiktok.com", "tiktok.com"),
    ("redd.it", "reddit.com"),
    ("old.reddit.com", "reddit.com"),
];

#[derive(Debug, PartialEq, Eq)]
pub enum Target {
    /// The account where the link was.
    Same,
    /// The accounts of the site, at least one.
    Accounts(Vec<i32>),
    /// A window with the session of the account where the link was.
    Window,
    Browser,
}

/// Chooses where a link goes. `current` is the page where it was, and `to` its real destination.
pub fn target(accounts: &[Account], from: i32, current: Option<&Url>, to: &Url) -> Target {
    if is_sign_in(to) {
        return Target::Window;
    }
    let own = accounts.iter().find(|account| account.id == from).map(|account| &account.url);
    let here = || own.into_iter().chain(current);
    if here().any(|url| site(url) == site(to)) {
        return Target::Same;
    }
    let found: Vec<i32> = accounts
        .iter()
        .filter(|account| account.id != from && site(&account.url) == site(to))
        .map(|account| account.id)
        .collect();
    if !found.is_empty() {
        Target::Accounts(found)
    } else if here().any(|url| domain(url) == domain(to)) {
        // Other services of the site share its session, such as the documents of a Gmail account.
        Target::Window
    } else {
        Target::Browser
    }
}

/// Where a link ends, if it goes through a page that only redirects.
pub fn destination(url: &Url) -> Url {
    let host = url.host_str().unwrap_or_default();
    REDIRECTS
        .iter()
        .filter(|(from, path, _)| {
            let is_host = if from.starts_with('.') { host.ends_with(from) } else { host == *from };
            is_host && url.path().trim_end_matches('/') == path.trim_end_matches('/')
        })
        .find_map(|(_, _, name)| {
            let (_, to) = url.query_pairs().find(|(key, _)| key == name)?;
            Url::parse(&to).ok().filter(|to| matches!(to.scheme(), "http" | "https"))
        })
        .unwrap_or_else(|| url.clone())
}

/// The links of WhatsApp lead to its program for Windows. This is the same place on the web.
pub fn for_account(url: &Url) -> Url {
    let path = url.path().trim_matches('/');
    let mut web = Url::parse("https://web.whatsapp.com/").expect("the link is valid");
    match url.host_str() {
        Some("wa.me") if !path.is_empty() && path.bytes().all(|byte| byte.is_ascii_digit()) => {
            web.set_path("send");
            web.query_pairs_mut().append_pair("phone", path).extend_pairs(url.query_pairs());
        }
        Some("api.whatsapp.com") if path == "send" => {
            web.set_path(path);
            web.set_query(url.query());
        }
        Some("chat.whatsapp.com") if !path.is_empty() && !path.contains('/') => {
            web.set_path("accept");
            web.query_pairs_mut().append_pair("code", path);
        }
        _ => return url.clone(),
    }
    web
}

pub fn is_whatsapp(url: &Url) -> bool {
    site(url) == "whatsapp.com"
}

/// What identifies a site, whatever address it is opened with. Other subdomains, such as
/// "studio.youtube.com", are another one.
fn site(url: &Url) -> String {
    let host = url.host_str().unwrap_or_default();
    let host = ["www.", "web.", "m.", "mobile."]
        .iter()
        .find_map(|prefix| host.strip_prefix(prefix))
        .unwrap_or(host);
    let alias = ALIASES.iter().find(|(other, _)| *other == host);
    alias.map_or(host, |(_, site)| site).to_owned()
}

/// The part of the address that one owner has: "google.com" for "mail.google.com".
fn domain(url: &Url) -> &str {
    let Some(host) = url.domain() else { return url.host_str().unwrap_or_default() };
    let dots: Vec<usize> = host.rmatch_indices('.').map(|(at, _)| at).collect();
    // Some countries use two parts after the name, such as "co.uk" and "com.ar".
    let is_long = dots.len() > 1 && host.len() - dots[0] == 3 && dots[0] - dots[1] <= 4;
    dots.get(if is_long { 2 } else { 1 }).map_or(host, |at| &host[at + 1..])
}

/// Signing in to a site with an account of another needs the window that the site asked for.
fn is_sign_in(url: &Url) -> bool {
    let first = url.host_str().unwrap_or_default().split('.').next().unwrap_or_default();
    let path = url.path().to_ascii_lowercase();
    ["accounts", "login", "signin", "auth", "appleid", "sso"].contains(&first)
        || path.contains("oauth")
        || path.contains("openid")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{AccountDraft, Config, LogoSource, ViewMode};

    fn url(text: &str) -> Url {
        Url::parse(text).unwrap()
    }

    fn accounts() -> Vec<Account> {
        let mut config = Config::default();
        for site in [
            "https://web.whatsapp.com/",
            "https://www.instagram.com/",
            "https://instagram.com/tienda",
            "https://x.com/",
            "https://mail.google.com/",
        ] {
            config.add(AccountDraft {
                name: site.into(),
                url: url(site),
                mode: ViewMode::Desktop,
                keep_active: false,
                notices: true,
                group: None,
                logo: LogoSource::Site,
            });
        }
        config.accounts
    }

    #[test]
    fn links_go_to_the_accounts_of_their_site() {
        let accounts = accounts();
        let ids: Vec<i32> = accounts.iter().map(|account| account.id).collect();
        let go = |from: usize, to| target(&accounts, ids[from], None, &url(to));
        assert_eq!(go(0, "https://x.com/a/status/1"), Target::Accounts(vec![ids[3]]));
        assert_eq!(go(0, "https://twitter.com/a"), Target::Accounts(vec![ids[3]]));
        assert_eq!(go(0, "https://www.instagram.com/p/1"), Target::Accounts(vec![ids[1], ids[2]]));
        assert_eq!(go(1, "https://instagram.com/p/1"), Target::Same);
        assert_eq!(go(1, "https://wa.me/56900000000"), Target::Accounts(vec![ids[0]]));
        assert_eq!(go(0, "https://example.com/"), Target::Browser);
        assert_eq!(go(0, "https://google.com/"), Target::Browser, "Gmail is not Google");
        assert_eq!(go(0, "https://notx.com/"), Target::Browser);
    }

    #[test]
    fn what_needs_the_session_of_the_page_opens_in_a_window() {
        let accounts = accounts();
        let (chat, gmail) = (accounts[0].id, accounts[4].id);
        let go = |from, to| target(&accounts, from, None, &url(to));
        assert_eq!(go(gmail, "https://docs.google.com/document/1"), Target::Window);
        assert_eq!(go(chat, "https://accounts.google.com/signin"), Target::Window);
        assert_eq!(go(chat, "https://x.com/i/oauth2/authorize"), Target::Window);
    }

    #[test]
    fn the_page_that_an_account_has_open_counts_as_its_own() {
        let (accounts, here) = (accounts(), url("https://example.com/a"));
        let to = url("https://example.com/b");
        assert_eq!(target(&accounts, accounts[0].id, Some(&here), &to), Target::Same);
    }

    #[test]
    fn finds_where_a_redirect_ends() {
        for from in [
            "https://l.instagram.com/?u=https%3A%2F%2Fx.com%2Fa%3Fb%3D1&e=AT0",
            "https://l.facebook.com/l.php?u=https%3A%2F%2Fx.com%2Fa%3Fb%3D1",
            "https://www.google.com/url?q=https://x.com/a?b%3D1&sa=D",
            "https://eur01.safelinks.protection.outlook.com/?url=https%3A%2F%2Fx.com%2Fa%3Fb%3D1",
        ] {
            assert_eq!(destination(&url(from)).as_str(), "https://x.com/a?b=1", "{from}");
        }
        for same in [
            "https://www.instagram.com/?u=https://x.com/",
            "https://l.instagram.com/?u=file:///C:/a.txt",
            "https://l.instagram.com/",
        ] {
            assert_eq!(destination(&url(same)).as_str(), same);
        }
    }

    #[test]
    fn whatsapp_links_open_on_its_web() {
        let web = |from| for_account(&url(from)).to_string();
        assert_eq!(
            web("https://wa.me/56911112222?text=Hola%20t%C3%BA"),
            "https://web.whatsapp.com/send?phone=56911112222&text=Hola+t%C3%BA"
        );
        assert_eq!(
            web("https://api.whatsapp.com/send/?phone=569&text=a"),
            "https://web.whatsapp.com/send?phone=569&text=a"
        );
        assert_eq!(
            web("https://chat.whatsapp.com/AbC1"),
            "https://web.whatsapp.com/accept?code=AbC1"
        );
        assert_eq!(web("https://wa.me/message/ABC"), "https://wa.me/message/ABC");
        assert_eq!(web("https://x.com/a"), "https://x.com/a");
    }

    #[test]
    fn domains_of_one_owner() {
        for (from, owner) in [
            ("https://mail.google.com/", "google.com"),
            ("https://x.com/", "x.com"),
            ("https://a.b.tienda.co.uk/", "tienda.co.uk"),
            ("https://www.tienda.com.ar/", "tienda.com.ar"),
            ("https://tienda.cl/", "tienda.cl"),
            ("http://127.0.0.1:80/", "127.0.0.1"),
            ("http://localhost/", "localhost"),
        ] {
            assert_eq!(domain(&url(from)), owner, "{from}");
        }
    }
}
