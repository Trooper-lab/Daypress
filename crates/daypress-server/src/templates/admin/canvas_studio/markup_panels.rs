//! Canvas Studio popovers: account menu, Widgets and presets, Layers, Pages, Devices, Project
//! settings, Guides and grid, and the selection stack.

pub const MARKUP_PANELS: &str = r##"
<div class="cs-pop" id="cs-menu" hidden>
  <p class="cs-pop-meta" id="cs-menu-who"></p>
  <a class="cs-pop-link" href="/d-admin/canvas">All canvas pages</a>
  <a class="cs-pop-link" href="/d-admin">Back to the dashboard</a>
  <div class="cs-pop-rule"></div>
  <button class="cs-pop-link cs-pop-btnlink" id="cs-menu-keys">Keyboard shortcuts</button>
</div>

<div class="cs-pop cs-lib" id="cs-widgets" hidden>
  <nav class="cs-lib-nav" id="cs-lib-nav" aria-label="Widgets and presets"></nav>
  <section class="cs-lib-main">
    <div class="cs-lib-head"><span class="cs-pop-title" id="cs-lib-title">Widgets</span>
      <label class="cs-lib-search"><svg viewBox="0 0 20 20"><circle cx="9" cy="9" r="5.5"/><path d="m13 13 4 4"/></svg><input type="search" id="cs-lib-search" placeholder="Search presets" aria-label="Search presets" spellcheck="false"></label></div>
    <div class="cs-tiles" id="cs-lib-tiles">
      <button class="cs-tool" draggable="true" data-tool="text" title="Text: click or drag onto the page"><span class="cs-ico ico-text"><svg viewBox="0 0 64 64"><circle cx="32" cy="32" r="31" fill="#fff"/><path d="M19 18h26M32 18v29" stroke="#111" stroke-width="3.4" fill="none"/></svg></span><span>Text</span></button>
      <button class="cs-tool" draggable="true" data-tool="heading" title="Heading: click or drag onto the page"><span class="cs-ico"><svg viewBox="0 0 64 64"><rect x="1" y="1" width="62" height="62" rx="10" fill="#e9e3d4"/><text x="32" y="45" text-anchor="middle" font-family="Georgia, serif" font-size="38" font-weight="700" fill="#16171b" stroke="none">Aa</text></svg></span><span>Heading</span></button>
      <button class="cs-tool" draggable="true" data-tool="image" title="Picture: click or drag onto the page"><span class="cs-ico"><svg viewBox="0 0 64 64"><rect x="1" y="1" width="62" height="62" rx="9" fill="#3f8f73"/><circle cx="44" cy="20" r="6" fill="#b8e6cf" stroke="none"/><path d="M1 50 22 30l15 15 9-8 17 15v1a9 9 0 0 1-9 9H10a9 9 0 0 1-9-9z" fill="#2c6d56" stroke="none"/></svg></span><span>Picture</span></button>
      <button class="cs-tool" draggable="true" data-tool="rect" title="Rectangle: click or drag onto the page"><span class="cs-ico"><svg viewBox="0 0 64 64"><rect x="3" y="3" width="27" height="27" rx="6" fill="#f5cf45" stroke="none"/><path d="M47 3 61 29H33z" fill="#f5cf45" stroke="none"/><path d="m16 34 4 8.5 9.2 1.3-6.7 6.4 1.6 9.2L16 55l-8.1 4.4 1.6-9.2-6.7-6.4 9.2-1.3z" fill="#f5cf45" stroke="none"/><circle cx="47" cy="47" r="14" fill="#f5cf45" stroke="none"/></svg></span><span>Shape</span></button>
      <button class="cs-tool" draggable="true" data-tool="ellipse" title="Circle: click or drag onto the page"><span class="cs-ico"><svg viewBox="0 0 64 64"><circle cx="32" cy="32" r="30" fill="#ee8a5a" stroke="none"/><circle cx="32" cy="32" r="13" fill="#f6c3a5" stroke="none"/></svg></span><span>Circle</span></button>
      <button class="cs-tool" draggable="true" data-tool="line" title="Line: click or drag onto the page"><span class="cs-ico"><svg viewBox="0 0 64 64"><path d="M6 58 58 6" stroke="#8fb7ff" stroke-width="7" stroke-linecap="round" fill="none"/></svg></span><span>Line</span></button>
      <button class="cs-tool" draggable="true" data-tool="video" title="Video: click or drag onto the page"><span class="cs-ico"><svg viewBox="0 0 64 64"><path d="M8 7.6c0-3.4 3.7-5.5 6.6-3.8l42.3 24.4a4.4 4.4 0 0 1 0 7.6L14.6 60.2C11.7 61.9 8 59.8 8 56.4z" fill="none" stroke="#3d6ff5" stroke-width="4.4"/></svg></span><span>Video</span></button>
      <button class="cs-tool" draggable="true" data-tool="button" title="Button: click or drag onto the page"><span class="cs-ico"><svg viewBox="0 0 64 64"><rect x="1" y="1" width="62" height="62" rx="8" fill="#c7291f" stroke="none"/><circle cx="32" cy="32" r="14" fill="#2b1412" stroke="none"/></svg></span><span>Button</span></button>
      <button class="cs-tool" draggable="true" data-tool="triangle" title="Triangle: click or drag onto the page"><span class="cs-ico"><svg viewBox="0 0 64 64"><path d="M32 6 60 56H4z" fill="#9b7bf0" stroke="none"/></svg></span><span>Triangle</span></button>
      <button class="cs-tool" draggable="true" data-tool="star" title="Star: click or drag onto the page"><span class="cs-ico"><svg viewBox="0 0 64 64"><path d="m32 3 8.6 20.5L62 25.4 45.6 40l5 21.6L32 50.3 13.4 61.6l5-21.6L2 25.4l21.4-1.9z" fill="#f2a33a" stroke="none"/></svg></span><span>Star</span></button>
      <button class="cs-tool" draggable="true" data-tool="embed" title="Embed code: click or drag onto the page"><span class="cs-ico"><svg viewBox="0 0 64 64"><rect x="1" y="1" width="62" height="62" rx="10" fill="#26272b"/><path d="m24 21-11 11 11 11M40 21l11 11-11 11" stroke="#9fe3c1" stroke-width="4.4" fill="none" stroke-linecap="round" stroke-linejoin="round"/></svg></span><span>Embed</span></button>
      <button class="cs-tool" draggable="true" data-tool="map" title="Map: click or drag onto the page"><span class="cs-ico"><svg viewBox="0 0 64 64"><rect x="1" y="1" width="62" height="62" rx="10" fill="#d6ead9"/><path d="M32 52S18 37.6 18 28a14 14 0 0 1 28 0c0 9.6-14 24-14 24z" fill="#e2483d" stroke="none"/><circle cx="32" cy="28" r="5" fill="#fff" stroke="none"/></svg></span><span>Map</span></button>
      <button class="cs-tool" draggable="true" data-tool="form" title="Form: click or drag onto the page"><span class="cs-ico"><svg viewBox="0 0 64 64"><rect x="1" y="1" width="62" height="62" rx="10" fill="#eef1fb"/><rect x="12" y="14" width="40" height="9" rx="2" fill="#fff" stroke="#9aa6d8" stroke-width="2"/><rect x="12" y="28" width="40" height="9" rx="2" fill="#fff" stroke="#9aa6d8" stroke-width="2"/><rect x="12" y="42" width="20" height="9" rx="4.5" fill="#3d5afe" stroke="none"/></svg></span><span>Form</span></button>
    </div>
    <div id="cs-presets" hidden></div>
  </section>
</div>

<aside class="cs-pop cs-pop-panel" id="cs-layers" hidden>
  <div class="cs-panel-head cs-layers-head"><span class="cs-pop-title">Layers</span>
    <button class="cs-icon-btn" id="cs-layers-more" aria-haspopup="true" aria-label="Layer actions"><svg viewBox="0 0 20 20"><circle cx="5" cy="10" r="1.2" fill="currentColor"/><circle cx="10" cy="10" r="1.2" fill="currentColor"/><circle cx="15" cy="10" r="1.2" fill="currentColor"/></svg></button>
  </div>
  <div class="cs-layers-menu" id="cs-layers-menu" hidden>
    <button data-lm="group">Group selection<span>⌘G</span></button>
    <button data-lm="ungroup">Ungroup<span>⇧⌘G</span></button>
    <button data-lm="lock">Lock or unlock selection<span>⇧⌘L</span></button>
    <button data-lm="expand">Expand all groups</button>
    <button data-lm="collapse">Collapse all groups</button>
  </div>
  <ol id="cs-layers-list"></ol>
  <button class="cs-layer-bg" id="cs-layers-bg"><i id="cs-layers-bg-sw"></i><span>Background</span></button>
</aside>

  <!-- Pages popover -->
  <div class="cs-pop cs-light" id="cs-pages" hidden>
    <div class="cs-lt-head">
      <span class="cs-lt-title">Pages</span>
      <button class="cs-lt-arrow" id="cs-pages-prev" title="Previous page" aria-label="Previous page"><svg viewBox="0 0 20 20"><path d="M15 10H5M9 6l-4 4 4 4"/></svg></button>
      <button class="cs-lt-arrow" id="cs-pages-next" title="Next page" aria-label="Next page"><svg viewBox="0 0 20 20"><path d="M5 10h10M11 6l4 4-4 4"/></svg></button>
    </div>
    <ol id="cs-pages-list"></ol>
    <div class="cs-lt-foot">
      <button class="cs-lt-plus" id="cs-page-new" title="New page" aria-label="New page"><svg viewBox="0 0 24 24"><path d="M12 3.5v17M3.5 12h17"/></svg></button>
      <a class="cs-lt-link" href="/d-admin/canvas">All pages</a>
    </div>
  </div>

<div class="cs-pop cs-light" id="cs-devices-pop" hidden>
  <div class="cs-lt-head"><span class="cs-lt-title">Devices</span><span class="cs-muted">(D)</span></div>
  <div id="cs-devices" role="tablist" aria-label="Device"></div>
  <p class="cs-lt-note cs-pad">Tablet and mobile follow desktop, scaled, until you move something there.</p>
</div>

<div class="cs-pop cs-light" id="cs-project" hidden>
  <div class="cs-lt-head"><span class="cs-lt-title">Project settings</span></div>
  <div class="cs-proj-body">
    <label class="cs-proj-f"><span>Title</span><input id="cs-title" placeholder="Give your page a name" spellcheck="false"></label>
    <label class="cs-proj-f"><span>Description</span><textarea id="cs-desc" rows="2" placeholder="What's it about? Search engines and link previews show this."></textarea></label>
    <div class="cs-proj-f"><span>URL</span><div class="cs-proj-url"><span id="cs-site-url"></span><input id="cs-slug" spellcheck="false" autocomplete="off" aria-label="Page address"></div></div>
    <div class="cs-proj-row"><span>Protect with a password</span><button class="cs-switch" id="cs-pw-switch" role="switch" aria-checked="false" aria-label="Protect with a password"><i></i></button></div>
    <label class="cs-proj-f" id="cs-pw-field" hidden><span>Password</span><input id="cs-pw" type="text" autocomplete="off" spellcheck="false" placeholder="Visitors type this to see the page"></label>
    <button class="cs-proj-row cs-proj-action" id="cs-page-settings"><span>Page size, background and mobile</span><svg viewBox="0 0 20 20"><path d="m8 5 5 5-5 5" fill="currentColor"/></svg></button>
    <a class="cs-proj-row cs-proj-action" id="cs-full-settings" href="__CS_FULL_SETTINGS_HREF__"><span>Page Settings (SEO, Header/Footer, i18n)</span><svg viewBox="0 0 20 20"><path d="m8 5 5 5-5 5" fill="currentColor"/></svg></a>
    <button class="cs-proj-row cs-proj-action" id="cs-save-template"><span>Save page as a preset</span><svg viewBox="0 0 20 20"><path d="m8 5 5 5-5 5" fill="currentColor"/></svg></button>
  </div>
  <div class="cs-proj-links">
    <a href="/d-admin/headers-footers" target="_blank" rel="noopener">Code</a>
    <a href="/d-admin/options-general" target="_blank" rel="noopener">Domain</a>
    <button id="cs-export">Export &amp; Submit</button>
  </div>
  <p class="cs-lt-note cs-pad" id="cs-proj-state"></p>
  <button class="cs-publish" id="cs-publish">Publish</button>
</div>

  <!-- Guides and grid -->
  <div class="cs-pop cs-light" id="cs-guides-pop" hidden>
    <div class="cs-lt-card" id="cs-guides-card"></div>
    <div class="cs-tglgrid">
      <button class="cs-tgl" data-tgl="guides"><b>Guides</b><span>H</span></button>
      <button class="cs-tgl" data-tgl="grid"><b>Grid</b><span>G</span></button>
      <button class="cs-tgl" data-tgl="snap"><b>Snap</b><span>S</span></button>
      <button class="cs-tgl" data-tgl="sizes"><b>Sizes</b><span>X</span></button>
    </div>
  </div>

<div class="cs-stackpop" id="cs-selpop" hidden>
  <button class="cs-sq" id="cs-sel-blocks" data-tip="Blocks (B)"><svg viewBox="0 0 24 24"><rect x="4.5" y="4.5" width="15" height="11" fill="currentColor" stroke="none" opacity=".85"/><path d="M4 19.5h16"/></svg></button>
  <button class="cs-sq" id="cs-sel-lock" data-tip="Lock selection (⇧⌘L)"><svg viewBox="0 0 24 24"><path d="M4 3.8 16.5 9.2l-5.4 1.7-2.3 5.7z"/><rect x="14" y="15" width="7" height="5.5" rx="1"/><path d="M15.5 15v-1.6a2 2 0 0 1 4 0V15"/></svg></button>
  <button class="cs-sq" id="cs-sel-comment" data-tip="Comments (C)"><svg viewBox="0 0 24 24"><path d="M12 4.5c4.4 0 8 3 8 6.8s-3.6 6.7-8 6.7c-1 0-2-.1-2.9-.4L5 19.5l1.1-3.6C4.8 14.7 4 13.1 4 11.3 4 7.5 7.6 4.5 12 4.5z"/></svg></button>
</div>
<div class="cs-pop cs-light" id="cs-helppop" hidden>
  <div class="cs-lt-head"><span class="cs-lt-title">Help</span></div>
  <div class="cs-help-tiles">
    <button data-help="tour"><i style="background:#16171b"><svg viewBox="0 0 48 48"><path d="M10 8v32M17 8v32M24 8v32M31 8v32M38 8v32" stroke="#fff" stroke-width="3.2"/></svg></i><span>Product tour</span></button>
    <button data-help="keys"><i style="background:#7c1f8e"><svg viewBox="0 0 48 48"><path d="M24 13c3-6 11-5 11 1s-7 8-11 10c4 2 11 4 11 10s-8 7-11 1c-3 6-11 5-11-1s7-8 11-10c-4-2-11-4-11-10s8-7 11-1z" fill="#fff" stroke="none"/></svg></i><span>Shortcuts</span></button>
    <a data-help="docs" href="/d-admin/getting-started" target="_blank" rel="noopener"><i style="background:#f0a84a"><svg viewBox="0 0 48 48"><path d="M8 10h32M8 17h32M8 24h32M8 31h32M8 38h32" stroke="#fff" stroke-width="3.4" stroke-linecap="round"/></svg></i><span>Help page</span></a>
    <button data-help="templates"><i style="background:#3d9a3d"><svg viewBox="0 0 48 48"><g fill="#fff" stroke="none"><circle cx="12" cy="12" r="3"/><circle cx="24" cy="12" r="3"/><circle cx="36" cy="12" r="3"/><circle cx="12" cy="24" r="3"/><circle cx="24" cy="24" r="3"/><circle cx="36" cy="24" r="3"/><circle cx="12" cy="36" r="3"/><circle cx="24" cy="36" r="3"/><circle cx="36" cy="36" r="3"/></g></svg></i><span>Presets</span></button>
    <a data-help="updates" href="/d-admin/updates" target="_blank" rel="noopener"><i style="background:#df5f2b"><svg viewBox="0 0 48 48"><path d="M12 36 36 12" stroke="#fff" stroke-width="4" stroke-linecap="round"/></svg></i><span>Daypress updates</span></a>
    <a data-help="support" href="https://github.com/Trooper-lab/Daypress/issues" target="_blank" rel="noopener"><i style="background:#3d7df6"><svg viewBox="0 0 48 48"><path d="M10 12h28v18H22l-8 7v-7h-4z" fill="#fff" stroke="none"/></svg></i><span>Ask for help</span></a>
  </div>
  <div class="cs-proj-row cs-help-tips"><span>Contextual tips</span><button class="cs-switch" id="cs-tips-switch" role="switch" aria-checked="true" aria-label="Contextual tips"><i></i></button></div>
</div>

<div id="cs-tour" hidden><div id="cs-tour-ring"></div><div id="cs-tour-card"><p id="cs-tour-text"></p><div class="cs-note-acts"><span class="cs-muted" id="cs-tour-step"></span><button id="cs-tour-skip">Skip</button><button class="primary" id="cs-tour-next">Next</button></div></div></div>

<div id="cs-blk-acts" hidden>
  <button class="cs-blk-act" data-ba="dup" title="Duplicate block" aria-label="Duplicate block"><svg viewBox="0 0 24 24"><rect x="8" y="8" width="11" height="11" rx="1.5" fill="currentColor" stroke="none"/><path d="M15.5 5.5h-9a1 1 0 0 0-1 1v9"/></svg></button>
  <button class="cs-blk-act" data-ba="del" title="Delete block and its space" aria-label="Delete block"><svg viewBox="0 0 24 24"><path d="m7 7 10 10M17 7 7 17"/></svg></button>
</div>

<div id="cs-pv" hidden>
  <div id="cs-pv-stage"><iframe id="cs-pv-frame" title="Page preview"></iframe></div>
  <div class="cs-pv-dock">
    <button class="cs-pv-publish" id="cs-pv-publish">Publish</button>
    <div class="cs-pv-pair">
      <button class="cs-pv-btn" id="cs-pv-view" data-tip="Viewer settings" aria-label="Viewer settings" aria-pressed="false"><svg viewBox="0 0 24 24"><path d="M12 2.8 20 7.4v9.2l-8 4.6-8-4.6V7.4z"/><circle cx="12" cy="12" r="3.2"/></svg></button>
      <button class="cs-pv-btn" id="cs-pv-share" data-tip="Share" aria-label="Share" aria-pressed="false"><svg viewBox="0 0 24 24"><path d="M12 15V3.5M7.5 8 12 3.5 16.5 8"/><path d="M7 11H5.5v9.5h13V11H17"/></svg></button>
    </div>
    <button class="cs-orb cs-pv-edit" id="cs-pv-edit" title="Back to editing (Esc)" aria-label="Back to editing"><svg viewBox="0 0 24 24"><path d="M15.5 4.5 19.5 8.5 8.5 19.5 3.8 20.2 4.5 15.5z"/><path d="m13.5 6.5 4 4"/></svg></button>
  </div>
  <div class="cs-pop cs-light cs-pv-pop" id="cs-pv-viewpop" hidden>
    <div class="cs-lt-head"><span class="cs-lt-title">Viewer settings</span></div>
    <div class="cs-pv-body">
      <span class="cs-pv-label">Screen</span>
      <div class="cs-pv-seg" id="cs-pv-size" role="radiogroup" aria-label="Screen size">
        <button data-w="0" role="radio">Full window</button><button data-w="768" role="radio">Tablet</button><button data-w="375" role="radio">Mobile</button>
      </div>
      <p class="cs-lt-note">See how the page behaves at each width. Visitors see the size that fits their screen.</p>
      <button class="cs-proj-row cs-proj-action" id="cs-pv-reload"><span>Reload the preview</span><svg viewBox="0 0 20 20"><path d="m8 5 5 5-5 5" fill="currentColor"/></svg></button>
    </div>
  </div>
  <div class="cs-pop cs-light cs-pv-pop" id="cs-pv-sharepop" hidden>
    <div class="cs-lt-head"><span class="cs-lt-title">Share</span></div>
    <div class="cs-pv-body">
      <div class="cs-pv-link"><input id="cs-pv-url" readonly aria-label="Page link"><button id="cs-pv-copy">Copy</button></div>
      <p class="cs-lt-note" id="cs-pv-share-note"></p>
      <a class="cs-proj-row cs-proj-action" id="cs-pv-open" target="_blank" rel="noopener"><span>Open in a new tab</span><svg viewBox="0 0 20 20"><path d="m8 5 5 5-5 5" fill="currentColor"/></svg></a>
      <button class="cs-proj-row cs-proj-action" id="cs-pv-export"><span>Download as HTML</span><svg viewBox="0 0 20 20"><path d="m8 5 5 5-5 5" fill="currentColor"/></svg></button>
    </div>
  </div>
</div>
"##;
