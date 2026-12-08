//! Canvas Studio page shell: a full-screen workspace and one floating, movable toolbar: account
//! menu, Pages, Devices, Layers and Widgets, then selection, guides and grid, project settings,
//! help, save status, zoom and preview. The popovers live in `markup_panels.rs`.

pub const MARKUP: &str = r##"
<div id="cs-app">
  <main id="cs-stage">
    <div id="cs-stage-inner">
      <div id="cs-device-label"></div>
      <div id="cs-frame">
        <div id="cs-board"></div>
        <div id="cs-ui">
          <div id="cs-grid"></div>
          <div id="cs-cols"></div>
          <div id="cs-guides"></div>
          <div id="cs-marquee" hidden></div>
          <div id="cs-sel"></div>
        </div>
        <div id="cs-blocks" hidden></div>
        <div id="cs-notes"></div>
        <div id="cs-height" title="Drag to change the page height"><i></i><span></span></div>
      </div>
      <div id="cs-stack-note" hidden>
        Mobile is set to stack automatically: every element sits in one column, in page order.
        <button class="cs-link" id="cs-unstack">Arrange mobile by hand</button>
      </div>
    </div>
    <!--CS_BANNER_SLOT-->
  </main>

  <!-- One floating toolbar: drag it by the handle; it settles on the nearer side -->
  <div id="cs-toolbar" class="cs-tb" role="toolbar" aria-label="Canvas Studio" aria-orientation="vertical">
    <button class="cs-tb-grip" id="cs-tb-grip" title="Drag to move the toolbar. Double-click to put it back." aria-label="Move the toolbar"><svg viewBox="0 0 24 12"><g fill="currentColor" stroke="none"><circle cx="7" cy="3" r="1.4"/><circle cx="12" cy="3" r="1.4"/><circle cx="17" cy="3" r="1.4"/><circle cx="7" cy="9" r="1.4"/><circle cx="12" cy="9" r="1.4"/><circle cx="17" cy="9" r="1.4"/></g></svg></button>
    <button class="cs-orb" id="cs-menu-btn" aria-haspopup="true" aria-expanded="false" title="Menu"><span id="cs-initials">D</span></button>
    <nav class="cs-dock" aria-label="Tools">
      <button class="cs-dk" id="cs-pages-btn" title="Pages" aria-label="Pages" aria-pressed="false"><svg viewBox="0 0 24 24"><path d="M9.5 7.5 12 6v10.5"/><path d="M4 20.5h16"/></svg></button>
      <button class="cs-dk" id="cs-devices-btn" title="Devices (D)" aria-label="Devices" aria-pressed="false"><span id="cs-devices-ico"><svg viewBox="0 0 24 24"><rect x="3" y="4.5" width="18" height="12" rx="1.2"/><path d="M8.5 20h7M12 16.5V20"/></svg></span></button>
      <button class="cs-dk" id="cs-layers-btn" title="Layers (L)" aria-label="Layers" aria-pressed="false"><svg viewBox="0 0 24 24"><path d="m12 4 8.5 4.5L12 13 3.5 8.5z"/><path d="m3.5 12.5 8.5 4.5 8.5-4.5"/><path d="m3.5 16 8.5 4.5 8.5-4.5"/></svg></button>
      <button class="cs-dk" id="cs-add-btn" title="Widgets" aria-label="Widgets" aria-pressed="false"><svg viewBox="0 0 24 24"><path d="M12 3.5v17M3.5 12h17"/></svg></button>
    </nav>
    <nav class="cs-dock" aria-label="View">
      <button class="cs-dk" id="cs-select-btn" title="Selection and comments" aria-label="Selection and comments" aria-pressed="false"><svg viewBox="0 0 24 24"><path d="M5 3.8 19.5 10l-6.3 2-2.7 6.6z"/><path d="m13.2 12 5.3 6.3"/></svg></button>
      <button class="cs-dk" id="cs-grid-btn" title="Guides and grid" aria-label="Guides and grid" aria-pressed="false"><svg viewBox="0 0 24 24"><path d="M6 3.5v17M12 3.5v17M18 3.5v17"/></svg></button>
      <button class="cs-dk" id="cs-project-btn" title="Project settings (P)" aria-label="Project settings" aria-pressed="false"><svg viewBox="0 0 24 24"><rect x="3.5" y="4" width="17" height="7" rx="3.5"/><rect x="3.5" y="13" width="17" height="7" rx="3.5"/><circle cx="16.5" cy="7.5" r="1.4"/><circle cx="7.5" cy="16.5" r="1.4"/></svg></button>
      <button class="cs-dk" id="cs-help-btn" title="Help (?)" aria-label="Help" aria-pressed="false"><svg viewBox="0 0 24 24"><path d="M8.8 8.6a3.3 3.3 0 1 1 4.4 3.1c-.8.3-1.2.9-1.2 1.7v1"/><circle cx="12" cy="18.3" r=".6" fill="currentColor"/></svg></button>
    </nav>
    <div class="cs-tb-meta">
      <span id="cs-status" class="cs-status" role="status"></span>
      <button class="cs-tb-zoom" id="cs-zoom-val" title="Zoom. Click to fit (⌘0)">100%</button>
    </div>
    <a class="cs-orb cs-eye" id="cs-preview" target="_blank" rel="noopener" title="Preview the page" aria-label="Preview the page"><svg viewBox="0 0 24 24"><path d="M2 12s3.6-6.5 10-6.5S22 12 22 12s-3.6 6.5-10 6.5S2 12 2 12z"/><circle cx="12" cy="12" r="3.4"/></svg></a>
  </div>
    <button class="cs-blocks-pill" id="cs-blocks-pill" hidden title="Turn off Blocks (B)"><b>Blocks</b><span class="on">On</span><span class="off">Turn Off</span></button>

  <button class="cs-pagenav" id="cs-prev" title="Previous page" aria-label="Previous page" hidden><svg viewBox="0 0 24 48"><path d="M20 4 4 24l16 20"/></svg></button>
  <button class="cs-pagenav" id="cs-next" title="Next page" aria-label="Next page" hidden><svg viewBox="0 0 24 48"><path d="m4 4 16 20L4 44"/></svg></button>

  <aside id="cs-inspector" class="cs-pop cs-pop-panel" aria-label="Properties" hidden></aside>
</div>

<div id="cs-help" class="cs-modal" hidden>
  <div class="cs-modal-card" role="dialog" aria-label="Keyboard shortcuts">
    <div class="cs-panel-head"><span>Keyboard shortcuts</span><button class="cs-icon-btn" data-close aria-label="Close"><svg viewBox="0 0 20 20"><path d="m5 5 10 10M15 5 5 15"/></svg></button></div>
    <dl class="cs-keys">
      <dt>T</dt><dd>Add text</dd>
      <dt>C</dt><dd>Comment mode: click the page to leave a note</dd>
      <dt>B</dt><dd>Blocks: drag the space between rows of elements</dd>
      <dt>D / P</dt><dd>Devices, project settings</dd>
      <dt>Drag</dt><dd>Move. Hold ⌥ to duplicate, ⌘ to skip snapping</dd>
      <dt>⇧ + handle</dt><dd>Resize keeping proportions</dd>
      <dt>Double-click</dt><dd>Edit text</dd>
      <dt>Arrows</dt><dd>Nudge 1 px, with ⇧ 10 px</dd>
      <dt>⌘D</dt><dd>Duplicate</dd>
      <dt>⌘C / ⌘V</dt><dd>Copy, paste (works across devices)</dd>
      <dt>] / [</dt><dd>Bring forward, send backward</dd>
      <dt>⌫</dt><dd>Delete</dd>
      <dt>⌘A</dt><dd>Select all</dd>
      <dt>1 / 2 / 3</dt><dd>Desktop, tablet, mobile</dd>
      <dt>H / G</dt><dd>Column guides, grid on or off</dd>
      <dt>S / X</dt><dd>Snapping, size labels on or off</dd>
      <dt>⇧⌘L</dt><dd>Lock or unlock the selection</dd>
      <dt>⌘G / ⇧⌘G</dt><dd>Group, ungroup. ⌘-click picks one element inside a group</dd>
      <dt>⌥← / ⌥→</dt><dd>Previous, next page</dd>
      <dt>L</dt><dd>Layers</dd>
      <dt>⌘0 / ⌘+ / ⌘−</dt><dd>Fit, zoom in, zoom out</dd>
      <dt>⌘S</dt><dd>Save now (changes also save on their own)</dd>
    </dl>
  </div>
</div>
<div id="cs-toast" role="status" aria-live="polite"></div>
<input type="file" id="cs-file" accept="image/*" hidden>
"##;
