//! Canvas Studio start screen (`/d-admin/canvas` with no page): canvas pages to open, and a
//! button that creates a new one.

use crate::models::{DaypressPostResponse, DaypressSettingsResponse};
use crate::templates::utils::escape_html;

/// `pages` pairs each page with whether it is owned by Canvas Studio.
pub fn render_canvas_studio_start(
    settings: &DaypressSettingsResponse,
    pages: &[(DaypressPostResponse, bool)],
) -> String {
    let canvas: Vec<_> = pages
        .iter()
        .filter(|(p, c)| *c || p.editor_mode.eq_ignore_ascii_case("canvas"))
        .map(|(p, _)| p)
        .collect();
    let row = |p: &DaypressPostResponse| {
        let title = if p.title.rendered.trim().is_empty() {
            "Untitled".to_string()
        } else {
            escape_html(&p.title.rendered)
        };
        let status = if p.status == "publish" {
            "Published"
        } else {
            "Draft"
        };
        format!(
            r#"<li><a href="/d-admin/canvas?post={id}"><span class="t">{title}</span><span class="m">/{slug}/ · {status}</span></a></li>"#,
            id = p.id,
            slug = escape_html(&p.slug),
        )
    };
    let canvas_list = if canvas.is_empty() {
        r#"<p class="empty">No canvas pages yet. Create one to start with a blank artboard.</p>"#
            .to_string()
    } else {
        format!(
            "<ul>{}</ul>",
            canvas.iter().map(|p| row(p)).collect::<String>()
        )
    };
    let boot = super::script_json(&serde_json::json!({ "nonce": super::rest_nonce() }));
    format!(
        r##"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Canvas Studio · {site}</title>
<style>
* {{ box-sizing: border-box; }}
body {{ margin: 0; min-height: 100vh; background: #d8d9de; color: #16171b; font: 14px/1.45 -apple-system, BlinkMacSystemFont, "Inter", "Segoe UI", system-ui, sans-serif; }}
main {{ max-width: 640px; margin: 0 auto; padding: 64px 16px; }}
.back {{ color: #4a4d55; text-decoration: none; font-size: 13px; }}
.back:hover {{ color: #16171b; }}
h1 {{ margin: 18px 0 6px; font-size: 30px; line-height: 1.15; letter-spacing: -0.5px; }}
.lede {{ margin: 0 0 28px; color: #4a4d55; max-width: 52ch; }}
.card {{ background: #fff; border-radius: 12px; padding: 20px; box-shadow: 0 1px 3px rgba(22,23,27,.08), 0 10px 30px rgba(22,23,27,.06); }}
form {{ display: flex; gap: 8px; margin-bottom: 18px; }}
input {{ flex: 1; min-width: 0; height: 40px; padding: 0 12px; border: 1px solid #e3e4e8; border-radius: 8px; font: inherit; }}
input:focus {{ outline: none; border-color: #3d5afe; }}
button {{ height: 40px; padding: 0 18px; border: 0; border-radius: 8px; background: #16171b; color: #fff; font: 600 14px/1 inherit; font-family: inherit; cursor: pointer; }}
button:disabled {{ opacity: .6; }}
ul {{ list-style: none; margin: 0; padding: 0; }}
li a {{ display: flex; justify-content: space-between; gap: 12px; padding: 11px 12px; margin: 0 -12px; border-radius: 8px; color: inherit; text-decoration: none; }}
li a:hover {{ background: #f3f4f6; }}
.t {{ font-weight: 500; }}
.m {{ color: #8a8e97; font-size: 13px; white-space: nowrap; }}
.empty, .hint {{ color: #4a4d55; margin: 4px 0 0; }}
details {{ margin-top: 18px; border-top: 1px solid #e3e4e8; padding-top: 14px; }}
summary {{ cursor: pointer; color: #4a4d55; }}
.err {{ color: #c4291c; margin: -8px 0 14px; }}
:focus-visible {{ outline: 2px solid #3d5afe; outline-offset: 2px; }}
</style>
</head>
<body>
<main>
  <a class="back" href="/d-admin">← Dashboard</a>
  <h1>Canvas Studio</h1>
  <p class="lede">Design pages freely on an artboard. Place anything anywhere, and give desktop, tablet and mobile their own layout.</p>
  <div class="card">
    <form id="new">
      <input id="name" placeholder="Name of the new page" aria-label="Name of the new page" required>
      <button id="go">New canvas page</button>
    </form>
    <p class="err" id="err" hidden></p>
    {canvas_list}
  </div>
</main>
<script>
const BOOT = {boot};
document.getElementById("new").addEventListener("submit", async (e) => {{
  e.preventDefault();
  const btn = document.getElementById("go"), err = document.getElementById("err");
  btn.disabled = true; btn.textContent = "Creating…"; err.hidden = true;
  try {{
    const res = await fetch("/wp-json/wp/v2/pages", {{
      method: "POST", credentials: "same-origin",
      headers: {{ "Content-Type": "application/json", "X-WP-Nonce": BOOT.nonce }},
      body: JSON.stringify({{ title: document.getElementById("name").value.trim(), status: "draft", content: "", editor_mode: "canvas" }})
    }});
    const j = await res.json().catch(() => ({{}}));
    if (!res.ok || !j.id) throw new Error(j.message || res.statusText);
    location.href = "/d-admin/canvas?post=" + j.id;
  }} catch (ex) {{
    err.textContent = "Couldn't create the page: " + ex.message; err.hidden = false;
    btn.disabled = false; btn.textContent = "New canvas page";
  }}
}});
</script>
</body>
</html>"##,
        site = escape_html(&settings.title),
    )
}
