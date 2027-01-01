(() => {
  "use strict";

  const SIZE = 640;
  const CX = 320;
  const CY = 320;
  const DEG = Math.PI / 180;

  // Ring geometry. The page ring is deliberately compact; the item ring is
  // the outer ring that extends outward from it when a page is hovered.
  const PAGE_GEOM = {
    rIn: 76,
    rOut: 152,
    stroke: 12,
    gap: 10,
    labelMax: 104,
    labelMin: 58,
    fontMin: 11,
    fontMax: 13.5,
  };
  const SUB_GEOM = {
    rIn: 166,
    rOut: 286,
    stroke: 16,
    gap: 8,
    labelMax: 136,
    labelMin: 64,
    fontMin: 11,
    fontMax: 15,
  };
  const PAGE_HIT_MIN = 70;
  const PAGE_HIT_MAX = 160;
  const ITEM_HIT_MIN = 162;
  const ITEM_HIT_MAX = 294;

  const BASE_THEMES = {
    dark: { background: "#100c1bc0", text: "#ebe1ffff", accent: "#434078ff" },
    light: { background: "#fdf7ffd9", text: "#2b2a42ff", accent: "#cfc7ffff" },
  };

  const wheel = document.getElementById("wheel");
  const pageSvg = document.getElementById("page-svg");
  const pageLabels = document.getElementById("page-labels");
  const subRing = document.getElementById("sub-ring");
  const subSvg = document.getElementById("sub-svg");
  const subLabels = document.getElementById("sub-labels");
  const centerContent = document.getElementById("center-content");
  const centerIcon = document.getElementById("center-icon");
  const centerLabel = document.getElementById("center-label");
  const centerDesc = document.getElementById("center-desc");
  const centerHint = document.getElementById("center-hint");
  const errorMessage = document.getElementById("error-message");
  const errorPath = document.getElementById("error-path");
  const errorClose = document.getElementById("error-close");

  const tauri = window.__TAURI__ || {};
  const invoke =
    tauri.core && typeof tauri.core.invoke === "function"
      ? tauri.core.invoke.bind(tauri.core)
      : null;

  let payload = null;
  let pageHighlight = -1;
  let itemHighlight = -1;
  let activeLayer = "page";
  let outerOpen = false;
  let inputLocked = false;
  let pointerDown = false;
  let timeoutTimer = null;
  let swapTimer = null;
  let lastWheelAt = 0;
  let rightDownAt = 0;

  // ---------------------------------------------------------------- colors
  function parseColor(input) {
    if (typeof input !== "string") return null;
    const match = /^#([0-9a-fA-F]{6})([0-9a-fA-F]{2})?$/.exec(input.trim());
    if (!match) return null;
    const hex = match[1];
    return {
      r: parseInt(hex.slice(0, 2), 16),
      g: parseInt(hex.slice(2, 4), 16),
      b: parseInt(hex.slice(4, 6), 16),
      a: match[2] ? parseInt(match[2], 16) / 255 : 1,
    };
  }

  function colorOr(value, fallback) {
    return parseColor(value) || parseColor(fallback);
  }

  function cssColor(color) {
    return `rgba(${Math.round(color.r)}, ${Math.round(color.g)}, ${Math.round(
      color.b
    )}, ${Math.round(color.a * 1000) / 1000})`;
  }

  function mix(a, b, t) {
    return {
      r: a.r + (b.r - a.r) * t,
      g: a.g + (b.g - a.g) * t,
      b: a.b + (b.b - a.b) * t,
      a: a.a + (b.a - a.a) * t,
    };
  }

  function withAlpha(color, a) {
    return { r: color.r, g: color.g, b: color.b, a };
  }

  function linearChannel(value) {
    const v = value / 255;
    return v <= 0.03928 ? v / 12.92 : Math.pow((v + 0.055) / 1.055, 2.4);
  }

  function luminance(color) {
    return (
      0.2126 * linearChannel(color.r) +
      0.7152 * linearChannel(color.g) +
      0.0722 * linearChannel(color.b)
    );
  }

  function contrast(a, b) {
    const la = luminance(a);
    const lb = luminance(b);
    return (Math.max(la, lb) + 0.05) / (Math.min(la, lb) + 0.05);
  }

  // ---------------------------------------------------------------- themes
  function styleElement(id) {
    let el = document.getElementById(id);
    if (!el) {
      el = document.createElement("style");
      el.id = id;
      document.head.appendChild(el);
    }
    return el;
  }

  function applyTheme(theme) {
    theme = theme || {};
    if (!document.getElementById("rotary-theme-css")) {
      // Keep the palette style first and the custom theme style last so a
      // theme_file can override palette variables with normal CSS rules.
      styleElement("rotary-palette");
      styleElement("rotary-theme-css");
    }

    const prefersLight =
      window.matchMedia && window.matchMedia("(prefers-color-scheme: light)").matches;
    const mode =
      theme.mode === "auto" ? (prefersLight ? "light" : "dark") : theme.mode || "dark";
    const base = BASE_THEMES[mode] || BASE_THEMES.dark;
    const background = colorOr(theme.background, base.background);
    const text = colorOr(theme.text, base.text);
    const accent = colorOr(theme.accent, base.accent);

    const light = { r: 255, g: 255, b: 255, a: 1 };
    const dark = { r: 0, g: 0, b: 0, a: 1 };
    const pageSector = mix(background, accent, 0.2);
    const sector = mix(background, light, 0.045);
    const activeText =
      contrast(text, accent) >= 3.0
        ? text
        : luminance(accent) > 0.48
        ? { r: 18, g: 14, b: 30, a: 1 }
        : { r: 247, g: 242, b: 255, a: 1 };
    const centerSolid = mix(background, mode === "dark" ? dark : light, 0.08);
    const centerBg = withAlpha(centerSolid, Math.max(background.a, 0.94));

    const palette = {
      "--rotary-bg": cssColor(background),
      "--rotary-text": cssColor(text),
      "--rotary-accent": cssColor(accent),
      "--rotary-page-sector": cssColor(pageSector),
      "--rotary-sector": cssColor(sector),
      "--rotary-sector-active": cssColor(accent),
      "--rotary-active-text": cssColor(activeText),
      "--rotary-center-bg": cssColor(centerBg),
      "--rotary-center-solid": cssColor(withAlpha(centerSolid, 1)),
      "--rotary-card-bg": cssColor(
        withAlpha(mix(background, mode === "dark" ? dark : light, 0.06), Math.max(background.a, 0.9))
      ),
      "--rotary-border": cssColor(withAlpha(text, 0.18)),
      "--rotary-muted": cssColor(withAlpha(text, 0.62)),
      "--rotary-shadow": "rgba(0, 0, 0, 0.35)",
      "color-scheme": mode,
    };
    styleElement("rotary-palette").textContent =
      ":root {\n" +
      Object.entries(palette)
        .map(([key, value]) => `  ${key}: ${value};`)
        .join("\n") +
      "\n}\n";

    let custom = "";
    const cssVars = theme.cssVars || {};
    for (const [name, value] of Object.entries(cssVars)) {
      const key = name.startsWith("--") ? name : `--rotary-${name}`;
      custom += `:root { ${key}: ${value}; }\n`;
    }
    if (theme.extraCss) {
      custom += `\n${theme.extraCss}\n`;
    }
    styleElement("rotary-theme-css").textContent = custom;
  }

  function setFit() {
    const fit = Math.min(window.innerWidth || SIZE, window.innerHeight || SIZE) / SIZE;
    document.documentElement.style.setProperty("--fit", String(fit || 1));
  }

  // ---------------------------------------------------------------- state helpers
  function pages() {
    return payload && payload.ok ? payload.pages || [] : [];
  }

  function activePage() {
    return pages()[pageHighlight] || null;
  }

  function items() {
    const page = activePage();
    return page ? page.items || [] : [];
  }

  function subActiveIndex() {
    return activeLayer === "item" && outerOpen ? itemHighlight : -1;
  }

  function mod(value, n) {
    return ((value % n) + n) % n;
  }

  function clearTimers() {
    if (timeoutTimer) {
      clearTimeout(timeoutTimer);
      timeoutTimer = null;
    }
    if (swapTimer) {
      clearTimeout(swapTimer);
      swapTimer = null;
    }
  }

  function armTimeout() {
    if (timeoutTimer) {
      clearTimeout(timeoutTimer);
      timeoutTimer = null;
    }
    if (!payload || !payload.ok) return;
    if (payload.hold || !payload.timeoutMs || payload.timeoutMs <= 0) return;
    timeoutTimer = setTimeout(() => {
      timeoutTimer = null;
      if (inputLocked) return;
      dismiss("timeout");
    }, payload.timeoutMs);
  }

  function touch() {
    if (!payload || !payload.ok || inputLocked) return;
    armTimeout();
  }

  function escapeHtml(value) {
    return String(value == null ? "" : value)
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;")
      .replace(/'/g, "&#39;");
  }

  // ---------------------------------------------------------------- geometry
  function point(radius, angle) {
    return [CX + radius * Math.cos(angle), CY + radius * Math.sin(angle)];
  }

  function fullRingPath(rIn, rOut) {
    const outer = `M ${CX} ${CY - rOut} A ${rOut} ${rOut} 0 1 1 ${CX} ${
      CY + rOut
    } A ${rOut} ${rOut} 0 1 1 ${CX} ${CY - rOut} Z`;
    const inner = `M ${CX} ${CY - rIn} A ${rIn} ${rIn} 0 1 0 ${CX} ${
      CY + rIn
    } A ${rIn} ${rIn} 0 1 0 ${CX} ${CY - rIn} Z`;
    return outer + " " + inner;
  }

  function geometryFor(base, count) {
    if (count > 12) {
      return {
        ...base,
        stroke: 6,
        gap: Math.max(4, (360 / count) * 0.42),
      };
    }
    return base;
  }

  function pageCenterDeg(index, count) {
    return -90 + index * (360 / count);
  }

  function subFanSpan(pageCount, itemCount) {
    if (!pageCount || !itemCount) return 0;
    const parentSpan = 360 / pageCount;
    return Math.min(220, Math.max(130, parentSpan * 1.4, itemCount * 26));
  }

  // A single annular wedge centered at midDeg and spanning spanDeg degrees.
  // Used by both the page ring and the directional item fan.
  function wedgePath(midDeg, spanDeg, g) {
    const gap = Math.min(g.gap, Math.max(4, spanDeg * 0.28));
    const half = (spanDeg - gap) / 2;
    const a0 = (midDeg - half) * DEG;
    const a1 = (midDeg + half) * DEG;
    const r0 = g.rIn + g.stroke / 2;
    const r1 = g.rOut - g.stroke / 2;
    const [x0, y0] = point(r1, a0);
    const [x1, y1] = point(r1, a1);
    const [x2, y2] = point(r0, a1);
    const [x3, y3] = point(r0, a0);
    const large = spanDeg - gap > 180 ? 1 : 0;
    const f = (v) => v.toFixed(2);
    return (
      `M ${f(x0)} ${f(y0)} ` +
      `A ${f(r1)} ${f(r1)} 0 ${large} 1 ${f(x1)} ${f(y1)} ` +
      `L ${f(x2)} ${f(y2)} ` +
      `A ${f(r0)} ${f(r0)} 0 ${large} 0 ${f(x3)} ${f(y3)} Z`
    );
  }

  function indexForAngle(angle, count) {
    const step = 360 / count;
    return Math.floor((angle + step / 2) / step) % count;
  }

  function hitTest(event) {
    if (!payload || !payload.ok) return null;
    const rect = wheel.getBoundingClientRect();
    if (rect.width <= 0 || rect.height <= 0) return null;
    const x = ((event.clientX - rect.left) / rect.width) * SIZE;
    const y = ((event.clientY - rect.top) / rect.height) * SIZE;
    const dx = x - CX;
    const dy = y - CY;
    const radius = Math.hypot(dx, dy);
    if (radius < PAGE_HIT_MIN) return { layer: "center" };
    let angle = Math.atan2(dx, -dy) / DEG;
    if (angle < 0) angle += 360;
    if (radius <= PAGE_HIT_MAX) {
      const count = pages().length;
      if (!count) return null;
      return { layer: "page", index: indexForAngle(angle, count) };
    }
    if (
      outerOpen &&
      pageHighlight >= 0 &&
      radius >= ITEM_HIT_MIN &&
      radius <= ITEM_HIT_MAX
    ) {
      const count = items().length;
      const pageCount = pages().length;
      if (!count || !pageCount) return null;
      const center = pageCenterDeg(pageHighlight, pageCount);
      const span = subFanSpan(pageCount, count);
      let diff = angle - center;
      while (diff > 180) diff -= 360;
      while (diff < -180) diff += 360;
      // The outer menu only exists in the angular fan of the hovered page.
      if (Math.abs(diff) > span / 2) return null;
      const step = span / count;
      const index = Math.max(
        0,
        Math.min(count - 1, Math.floor((diff + span / 2) / step))
      );
      return { layer: "item", index };
    }
    return null;
  }

  // ---------------------------------------------------------------- rendering
  function makeLabel(item, index, active, x, y, labelWidth, fontSize) {
    const el = document.createElement("div");
    el.className = "sector-label" + (active ? " active" : "");
    el.dataset.index = String(index);
    el.style.left = `${x.toFixed(2)}px`;
    el.style.top = `${y.toFixed(2)}px`;
    el.style.width = `${labelWidth.toFixed(1)}px`;
    el.style.fontSize = `${fontSize.toFixed(1)}px`;
    el.innerHTML =
      `<span class="label-icon">${escapeHtml(item.icon || "•")}</span>` +
      `<span class="label-text">${escapeHtml(item.label || item.id || "")}</span>`;
    return el;
  }

  function drawPageRing(pageList, highlightIndex) {
    const count = pageList.length;
    if (!count) {
      pageSvg.innerHTML = "";
      pageLabels.textContent = "";
      return;
    }
    const g = geometryFor(PAGE_GEOM, count);
    const span = 360 / count;
    let svg = "";
    if (count === 1) {
      svg =
        `<path class="sector full${highlightIndex === 0 ? " active" : ""}" ` +
        `d="${fullRingPath(g.rIn, g.rOut)}" fill-rule="evenodd" data-index="0" />`;
    } else {
      for (let i = 0; i < count; i += 1) {
        svg +=
          `<path class="sector${i === highlightIndex ? " active" : ""}" ` +
          `d="${wedgePath(pageCenterDeg(i, count), span, g)}" ` +
          `stroke-width="${g.stroke}" data-index="${i}" />`;
      }
    }
    pageSvg.innerHTML = svg;

    pageLabels.textContent = "";
    const radius = (g.rIn + g.rOut) / 2;
    const arc = (2 * Math.PI * radius) / count;
    const labelWidth =
      count <= 1 ? g.labelMax : Math.max(g.labelMin, Math.min(g.labelMax, arc * 0.8));
    const fontSize = Math.max(g.fontMin, Math.min(g.fontMax, labelWidth / 8.4));
    for (let i = 0; i < count; i += 1) {
      const angle = pageCenterDeg(i, count) * DEG;
      const [x, y] = point(radius, angle);
      pageLabels.appendChild(
        makeLabel(pageList[i] || {}, i, i === highlightIndex, x, y, labelWidth, fontSize)
      );
    }
  }

  function drawSubFan(pageIndex, itemList, highlightIndex) {
    const count = itemList.length;
    const pageCount = pages().length;
    if (!count || !pageCount || pageIndex < 0 || pageIndex >= pageCount) {
      subSvg.innerHTML = "";
      subLabels.textContent = "";
      return;
    }
    const g = geometryFor(SUB_GEOM, count);
    const center = pageCenterDeg(pageIndex, pageCount);
    const fanSpan = subFanSpan(pageCount, count);
    const itemSpan = fanSpan / count;
    const firstMid = center - fanSpan / 2 + itemSpan / 2;
    let svg = "";
    for (let i = 0; i < count; i += 1) {
      const mid = firstMid + i * itemSpan;
      svg +=
        `<path class="sector${i === highlightIndex ? " active" : ""}" ` +
        `d="${wedgePath(mid, itemSpan, g)}" stroke-width="${g.stroke}" ` +
        `data-index="${i}" />`;
    }
    subSvg.innerHTML = svg;

    subLabels.textContent = "";
    const radius = (g.rIn + g.rOut) / 2;
    const arc = itemSpan * DEG * radius;
    const labelWidth = Math.max(g.labelMin, Math.min(g.labelMax, arc * 0.82));
    const fontSize = Math.max(g.fontMin, Math.min(g.fontMax, labelWidth / 8.4));
    for (let i = 0; i < count; i += 1) {
      const mid = firstMid + i * itemSpan;
      const [x, y] = point(radius, mid * DEG);
      subLabels.appendChild(
        makeLabel(itemList[i] || {}, i, i === highlightIndex, x, y, labelWidth, fontSize)
      );
    }
  }

  function setActive(container, selector, index) {
    container.querySelectorAll(selector).forEach((el) => {
      const i = Number(el.dataset.index);
      el.classList.toggle("active", i === index);
    });
  }

  function syncHighlights() {
    setActive(pageSvg, ".sector", pageHighlight);
    setActive(pageLabels, ".sector-label", pageHighlight);
    const subActive = subActiveIndex();
    setActive(subSvg, ".sector", subActive);
    setActive(subLabels, ".sector-label", subActive);
  }

  function renderCenter(animate) {
    if (!payload || !payload.ok) return;
    const pageList = pages();
    let icon = "✦";
    let label = "选择分类";
    let desc = "";
    let hint = `${pageList.length} 个分类 · 悬停展开`;

    if (activeLayer === "item" && outerOpen && pageHighlight >= 0 && itemHighlight >= 0) {
      const item = items()[itemHighlight];
      if (item) {
        icon = item.icon || "•";
        label = item.label || item.id || "";
        desc = item.description || "";
        hint = `${itemHighlight + 1}/${items().length} · 点击或 Enter 执行`;
      }
    } else if (pageHighlight >= 0 && activePage()) {
      const page = activePage();
      icon = page.icon || "•";
      label = page.label || page.id || "";
      desc = page.description || "";
      hint = outerOpen
        ? `${items().length} 项 · 滑入扇形选择`
        : `${pageList.length} 个分类 · 悬停展开`;
    }

    if (payload.testMode) hint = "测试 · " + hint;
    centerIcon.textContent = icon;
    centerLabel.textContent = label;
    centerDesc.textContent = desc;
    centerHint.textContent = hint;

    if (!animate || payload.noAnim) {
      centerContent.classList.remove("pop");
      return;
    }
    centerContent.classList.remove("pop");
    void centerContent.offsetWidth;
    centerContent.classList.add("pop");
  }

  function renderError() {
    wheel.classList.add("error");
    subRing.classList.remove("is-open", "is-swapping");
    pageSvg.innerHTML = "";
    pageLabels.textContent = "";
    subSvg.innerHTML = "";
    subLabels.textContent = "";
    errorMessage.textContent = (payload && payload.error) || "无法读取有效的配置文件";
    errorPath.textContent = (payload && payload.configPath) || "";
  }

  function triggerSubSwap() {
    if (!payload || payload.noAnim || !outerOpen) return;
    clearTimeout(swapTimer);
    subRing.classList.remove("is-swapping");
    void subRing.offsetWidth;
    subRing.classList.add("is-swapping");
    swapTimer = setTimeout(() => {
      swapTimer = null;
      subRing.classList.remove("is-swapping");
    }, 260);
  }

  // ---------------------------------------------------------------- transitions and actions
  function openPage(index, focusItem) {
    if (!payload || !payload.ok) return;
    const pageList = pages();
    if (index < 0 || index >= pageList.length) return;
    const wasOpen = outerOpen;
    const pageChanged = pageHighlight !== index;
    const nextLayer = focusItem ? "item" : "page";
    const nextItem = focusItem ? 0 : -1;
    if (!pageChanged && wasOpen && activeLayer === nextLayer && itemHighlight === nextItem) {
      return;
    }

    pageHighlight = index;
    outerOpen = true;
    activeLayer = nextLayer;
    itemHighlight = nextItem;

    if (
      pageChanged ||
      !wasOpen ||
      pageSvg.querySelectorAll(".sector").length !== pageList.length
    ) {
      drawPageRing(pageList, pageHighlight);
    }
    if (
      pageChanged ||
      !wasOpen ||
      subSvg.querySelectorAll(".sector").length !== items().length
    ) {
      drawSubFan(pageHighlight, items(), subActiveIndex());
    }

    if (!wasOpen) {
      subRing.classList.remove("is-open", "is-swapping");
      if (payload.noAnim) {
        subRing.classList.add("is-open");
      } else {
        requestAnimationFrame(() => {
          if (outerOpen) subRing.classList.add("is-open");
        });
      }
    } else if (pageChanged) {
      triggerSubSwap();
    }
    syncHighlights();
    renderCenter(true);
  }

  function hoverItem(index) {
    if (!payload || !payload.ok || !outerOpen) return;
    if (index < 0 || index >= items().length) return;
    if (activeLayer === "item" && itemHighlight === index) return;
    activeLayer = "item";
    itemHighlight = index;
    syncHighlights();
    renderCenter(true);
  }

  function collapseSub() {
    if (!outerOpen) return false;
    outerOpen = false;
    activeLayer = "page";
    itemHighlight = -1;
    clearTimeout(swapTimer);
    swapTimer = null;
    subRing.classList.remove("is-open", "is-swapping");
    syncHighlights();
    renderCenter(true);
    touch();
    return true;
  }

  function updateFromPointer(event) {
    if (!payload || !payload.ok || inputLocked) return;
    const hit = hitTest(event);
    if (!hit) return;
    if (hit.layer === "page") {
      openPage(hit.index, false);
    } else if (hit.layer === "item") {
      hoverItem(hit.index);
    }
  }

  function rotate(delta) {
    if (!payload || !payload.ok || inputLocked) return;
    if (activeLayer === "page" || pageHighlight < 0) {
      const count = pages().length;
      if (!count) return;
      if (pageHighlight < 0) {
        openPage(delta > 0 ? 0 : count - 1, false);
      } else {
        const next = mod(pageHighlight + delta, count);
        if (next !== pageHighlight) openPage(next, false);
      }
    } else {
      const count = items().length;
      if (!count) return;
      itemHighlight = mod((itemHighlight < 0 ? 0 : itemHighlight) + delta, count);
      syncHighlights();
      renderCenter(true);
    }
    touch();
  }

  function dismiss(reason) {
    if (inputLocked) return;
    inputLocked = true;
    clearTimers();
    pointerDown = false;
    subRing.classList.remove("is-open", "is-swapping");
    wheel.classList.remove("is-visible");
    if (invoke) {
      invoke("dismiss", { reason }).catch((error) => {
        console.error("[rotary] dismiss failed", error);
      });
    } else {
      console.warn("[rotary] dismiss requested outside Tauri:", reason);
    }
  }

  function goBack() {
    if (!payload) return;
    if (!payload.ok) {
      dismiss("back");
      return;
    }
    if (outerOpen) {
      collapseSub();
    } else {
      dismiss("back");
    }
  }

  function executeCurrentItem() {
    if (inputLocked || !payload || !payload.ok) return;
    if (activeLayer !== "item" || !outerOpen || pageHighlight < 0 || itemHighlight < 0) {
      return;
    }
    const page = pages()[pageHighlight];
    const item = page && (page.items || [])[itemHighlight];
    if (!page || !item) return;
    inputLocked = true;
    clearTimers();
    pointerDown = false;
    subRing.classList.remove("is-open", "is-swapping");
    wheel.classList.remove("is-visible");
    if (invoke) {
      invoke("execute_item", { pageId: page.id, itemId: item.id }).catch((error) => {
        console.error("[rotary] execute_item failed", error);
      });
    }
  }

  function handleConfirm() {
    if (!payload || !payload.ok || inputLocked) return;
    if (activeLayer === "page") {
      if (pageHighlight < 0) {
        openPage(0, false);
        return;
      }
      if (!outerOpen) {
        openPage(pageHighlight, false);
        return;
      }
      if (!items().length) return;
      activeLayer = "item";
      itemHighlight = 0;
      syncHighlights();
      renderCenter(true);
      return;
    }
    executeCurrentItem();
  }

  // ---------------------------------------------------------------- input handlers
  window.addEventListener("pointerdown", (event) => {
    if (event.button === 2) {
      event.preventDefault();
      rightDownAt = performance.now();
      touch();
      if (!inputLocked) goBack();
      return;
    }
    if (event.button !== 0) return;
    if (!payload || !payload.ok || inputLocked) return;
    pointerDown = true;
    touch();
    updateFromPointer(event);
  });

  window.addEventListener("pointermove", (event) => {
    touch();
    updateFromPointer(event);
  });

  window.addEventListener("pointerup", (event) => {
    if (event.button !== 0) return;
    const wasDown = pointerDown;
    pointerDown = false;
    touch();
    if (!wasDown || !payload || !payload.ok || inputLocked) return;
    const hit = hitTest(event);
    if (!hit) return;
    if (hit.layer === "item") {
      hoverItem(hit.index);
      if (activeLayer === "item" && outerOpen && itemHighlight === hit.index) {
        executeCurrentItem();
      }
    } else if (hit.layer === "center") {
      handleConfirm();
    }
  });

  window.addEventListener("pointercancel", () => {
    pointerDown = false;
  });

  window.addEventListener("contextmenu", (event) => {
    event.preventDefault();
    touch();
    const now = performance.now();
    if (now - rightDownAt > 600 && !inputLocked) {
      goBack();
    }
  });

  window.addEventListener(
    "wheel",
    (event) => {
      event.preventDefault();
      touch();
      if (!payload || !payload.ok || inputLocked) return;
      const now = performance.now();
      if (now - lastWheelAt < 65) return;
      lastWheelAt = now;
      if (!event.deltaY) return;
      rotate(event.deltaY > 0 ? 1 : -1);
    },
    { passive: false }
  );

  window.addEventListener("keydown", (event) => {
    touch();
    if (!payload) return;

    if (event.key === "Escape") {
      event.preventDefault();
      if (inputLocked) return;
      if (!payload.ok) {
        dismiss("escape");
      } else {
        goBack();
      }
      return;
    }

    if (!payload.ok) {
      if (event.key === "Enter" || event.key === " ") {
        event.preventDefault();
        if (!inputLocked) dismiss("enter");
      }
      return;
    }

    if (inputLocked) return;
    const key = event.key;
    if (key === "ArrowRight" || key === "ArrowDown") {
      event.preventDefault();
      rotate(1);
      return;
    }
    if (key === "ArrowLeft" || key === "ArrowUp") {
      event.preventDefault();
      rotate(-1);
      return;
    }
    if (key === "Enter") {
      event.preventDefault();
      if (!event.repeat) handleConfirm();
      return;
    }
    if (/^[1-9]$/.test(key)) {
      event.preventDefault();
      if (event.repeat) return;
      const index = Number(key) - 1;
      if (activeLayer === "page" || pageHighlight < 0) {
        if (index >= pages().length) return;
        openPage(index, true);
      } else {
        if (index >= items().length) return;
        itemHighlight = index;
        syncHighlights();
        renderCenter(true);
        executeCurrentItem();
      }
    }
  });

  errorClose.addEventListener("click", () => {
    if (!inputLocked) dismiss("error-close");
  });

  window.addEventListener("resize", setFit);

  // ---------------------------------------------------------------- backend entry point
  window.__rotaryShow = function (next) {
    if (typeof next === "string") {
      try {
        next = JSON.parse(next);
      } catch (error) {
        console.error("[rotary] invalid payload JSON", error);
        return;
      }
    }
    if (!next || typeof next !== "object") return;

    clearTimers();
    pointerDown = false;
    inputLocked = false;
    payload = next;
    setFit();
    applyTheme(next.theme);

    if (next.noAnim) {
      wheel.classList.add("no-anim");
    } else {
      wheel.classList.remove("no-anim");
    }
    wheel.classList.remove("is-visible", "error");
    subRing.classList.remove("is-open", "is-swapping");

    pageHighlight = -1;
    itemHighlight = -1;
    activeLayer = "page";
    outerOpen = false;

    if (next.ok) {
      const pageList = Array.isArray(next.pages) ? next.pages : [];
      if (next.initialPage && pageList.length) {
        const found = pageList.findIndex((page) => page.id === next.initialPage);
        if (found >= 0) {
          pageHighlight = found;
          outerOpen = true;
          activeLayer = "page";
          itemHighlight = -1;
        }
      }
      elementErrorClear();
      drawPageRing(pageList, pageHighlight);
      drawSubFan(pageHighlight, items(), subActiveIndex());
      syncHighlights();
      renderCenter(false);
    } else {
      renderError();
    }

    // Force a style flush so reopening replays the 120ms open animation.
    void wheel.offsetWidth;
    wheel.classList.add("is-visible");

    if (next.ok) {
      if (outerOpen) {
        if (next.noAnim) {
          subRing.classList.add("is-open");
        } else {
          subRing.classList.remove("is-open");
          void subRing.offsetWidth;
          requestAnimationFrame(() => {
            if (outerOpen) subRing.classList.add("is-open");
          });
        }
      }
      armTimeout();
    }

    requestAnimationFrame(() => {
      try {
        window.focus();
      } catch (_error) {
        // backend also calls set_focus()
      }
    });
  };

  function elementErrorClear() {
    wheel.classList.remove("error");
  }

  const ready = () => {
    if (invoke) {
      invoke("frontend_ready").catch((error) => {
        console.error("[rotary] frontend_ready failed", error);
      });
    } else {
      console.warn("[rotary] window.__TAURI__ is unavailable; UI is in preview mode");
    }
  };

  if (document.readyState === "complete" || document.readyState === "interactive") {
    setTimeout(ready, 0);
  } else {
    window.addEventListener("DOMContentLoaded", ready, { once: true });
  }
})();
