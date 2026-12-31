(() => {
  "use strict";

  const SIZE = 640;
  const CX = 320;
  const CY = 320;
  const R_OUT = 306;
  const R_IN = 126;
  const SW = 16;
  const R_LABEL = (R_IN + R_OUT) / 2;
  const CENTER_HIT = 112;
  const OUTER_HIT = R_OUT + 34;
  const DEG = Math.PI / 180;

  const BASE_THEMES = {
    dark: { background: "#100c1bc0", text: "#ebe1ffff", accent: "#434078ff" },
    light: { background: "#fdf7ffd9", text: "#2b2a42ff", accent: "#cfc7ffff" },
  };

  const wheel = document.getElementById("wheel");
  const ringSvg = document.getElementById("ring");
  const labelsEl = document.getElementById("labels");
  const centerIcon = document.getElementById("center-icon");
  const centerLabel = document.getElementById("center-label");
  const centerDesc = document.getElementById("center-desc");
  const centerHint = document.getElementById("center-hint");
  const errorMessage = document.getElementById("error-message");
  const errorClose = document.getElementById("error-close");
  const errorPath = document.getElementById("error-path");

  const tauri = window.__TAURI__ || {};
  const invoke =
    tauri.core && typeof tauri.core.invoke === "function"
      ? tauri.core.invoke.bind(tauri.core)
      : null;

  let payload = null;
  let stage = "page";
  let pageHighlight = 0;
  let activePageIndex = 0;
  let itemHighlight = 0;
  let inputLocked = false;
  let transitioning = false;
  let pointerDown = false;
  let timeoutTimer = null;
  let transitionTimer = null;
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
    const sector = mix(background, mode === "dark" ? light : light, 0.045);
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
  function entries() {
    if (!payload || !payload.ok) return [];
    if (stage === "page") return payload.pages || [];
    const page = (payload.pages || [])[activePageIndex];
    return page ? page.items || [] : [];
  }

  function highlightIndex() {
    return stage === "page" ? pageHighlight : itemHighlight;
  }

  function pageCount() {
    return payload && payload.ok ? (payload.pages || []).length : 0;
  }

  function escapeHtml(value) {
    return String(value == null ? "" : value)
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;")
      .replace(/'/g, "&#39;");
  }

  function mod(value, n) {
    return ((value % n) + n) % n;
  }

  function clearTimers() {
    if (timeoutTimer) {
      clearTimeout(timeoutTimer);
      timeoutTimer = null;
    }
    if (transitionTimer) {
      clearTimeout(transitionTimer);
      transitionTimer = null;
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

  // ---------------------------------------------------------------- geometry
  function point(radius, angle) {
    return [CX + radius * Math.cos(angle), CY + radius * Math.sin(angle)];
  }

  function fullRingPath() {
    const outer = `M ${CX} ${CY - R_OUT} A ${R_OUT} ${R_OUT} 0 1 1 ${CX} ${
      CY + R_OUT
    } A ${R_OUT} ${R_OUT} 0 1 1 ${CX} ${CY - R_OUT} Z`;
    const inner = `M ${CX} ${CY - R_IN} A ${R_IN} ${R_IN} 0 1 0 ${CX} ${
      CY + R_IN
    } A ${R_IN} ${R_IN} 0 1 0 ${CX} ${CY - R_IN} Z`;
    return outer + " " + inner;
  }

  function sectorPath(index, count) {
    if (count === 1) return fullRingPath();
    const span = 360 / count;
    const stroke = count > 12 ? 6 : SW;
    const gap = count > 12 ? Math.max(span * 0.42, 4) : 9;
    const half = (span - gap) / 2;
    const mid = -90 + index * span;
    const a0 = (mid - half) * DEG;
    const a1 = (mid + half) * DEG;
    const r0 = R_IN + stroke / 2;
    const r1 = R_OUT - stroke / 2;
    const [x0, y0] = point(r1, a0);
    const [x1, y1] = point(r1, a1);
    const [x2, y2] = point(r0, a1);
    const [x3, y3] = point(r0, a0);
    const f = (v) => v.toFixed(2);
    return (
      `M ${f(x0)} ${f(y0)} ` +
      `A ${f(r1)} ${f(r1)} 0 0 1 ${f(x1)} ${f(y1)} ` +
      `L ${f(x2)} ${f(y2)} ` +
      `A ${f(r0)} ${f(r0)} 0 0 0 ${f(x3)} ${f(y3)} Z`
    );
  }

  function hitIndex(event) {
    if (!payload || !payload.ok) return null;
    const list = entries();
    const count = list.length;
    if (!count) return null;
    const rect = wheel.getBoundingClientRect();
    if (rect.width <= 0 || rect.height <= 0) return null;
    const x = ((event.clientX - rect.left) / rect.width) * SIZE;
    const y = ((event.clientY - rect.top) / rect.height) * SIZE;
    const dx = x - CX;
    const dy = y - CY;
    const radius = Math.hypot(dx, dy);
    if (radius < CENTER_HIT || radius > OUTER_HIT) return null;
    if (count === 1) return 0;
    let angle = Math.atan2(dx, -dy) / DEG;
    if (angle < 0) angle += 360;
    const step = 360 / count;
    return Math.floor((angle + step / 2) / step) % count;
  }

  // ---------------------------------------------------------------- rendering
  function renderError() {
    wheel.classList.add("error");
    ringSvg.innerHTML = "";
    labelsEl.innerHTML = "";
    errorMessage.textContent =
      (payload && payload.error) || "无法读取有效的配置文件";
    errorPath.textContent = (payload && payload.configPath) || "";
  }

  function render() {
    if (!payload) return;
    if (!payload.ok) {
      renderError();
      return;
    }
    wheel.classList.remove("error");
    const list = entries();
    const count = list.length;
    const active = highlightIndex();

    let svg = "";
    if (count === 1) {
      svg =
        `<path class="sector full${active === 0 ? " active" : ""}" ` +
        `d="${sectorPath(0, 1)}" fill-rule="evenodd" />`;
    } else {
      for (let i = 0; i < count; i += 1) {
        const stroke = count > 12 ? 6 : SW;
        svg +=
          `<path class="sector${i === active ? " active" : ""}" ` +
          `d="${sectorPath(i, count)}" stroke-width="${stroke}" />`;
      }
    }
    ringSvg.innerHTML = svg;

    labelsEl.textContent = "";
    const span = 360 / count;
    const labelWidth =
      count <= 1
        ? 150
        : Math.max(64, Math.min(144, (2 * Math.PI * R_LABEL) / count * 0.8));
    const fontSize = Math.max(10.5, Math.min(15, labelWidth / 8.4));
    for (let i = 0; i < count; i += 1) {
      const item = list[i] || {};
      const angle = (-90 + i * span) * DEG;
      const [x, y] = point(R_LABEL, angle);
      const el = document.createElement("div");
      el.className = "sector-label" + (i === active ? " active" : "");
      el.style.left = `${x.toFixed(2)}px`;
      el.style.top = `${y.toFixed(2)}px`;
      el.style.width = `${labelWidth.toFixed(1)}px`;
      el.style.fontSize = `${fontSize.toFixed(1)}px`;
      el.innerHTML =
        `<span class="label-icon">${escapeHtml(item.icon || "•")}</span>` +
        `<span class="label-text">${escapeHtml(item.label || item.id || "")}</span>`;
      labelsEl.appendChild(el);
    }

    const current = list[active] || {};
    centerIcon.textContent = current.icon || "•";
    centerLabel.textContent = current.label || "";
    centerDesc.textContent = current.description || "";
    let hint;
    if (stage === "page") {
      hint = `${active + 1}/${count} 页 · 松开 / Enter 进入`;
    } else {
      hint = `${active + 1}/${count} · Enter 执行 · Esc 返回`;
    }
    if (payload.testMode) {
      hint = "测试 · " + hint;
    }
    centerHint.textContent = hint;
  }

  // ---------------------------------------------------------------- transitions and actions
  function withTransition(mutator) {
    if (inputLocked || transitioning) return;
    if (!payload || !payload.ok || payload.noAnim) {
      mutator();
      render();
      return;
    }
    transitioning = true;
    wheel.classList.add("is-switching");
    if (transitionTimer) clearTimeout(transitionTimer);
    transitionTimer = setTimeout(() => {
      transitionTimer = null;
      mutator();
      render();
      wheel.classList.remove("is-switching");
      transitioning = false;
      touch();
    }, 95);
  }

  function enterPage(index) {
    if (!payload || !payload.ok) return;
    if (index < 0 || index >= pageCount()) return;
    withTransition(() => {
      activePageIndex = index;
      pageHighlight = index;
      itemHighlight = 0;
      stage = "item";
    });
  }

  function goBack() {
    if (!payload) return;
    if (!payload.ok) {
      dismiss("back");
      return;
    }
    if (stage === "item") {
      withTransition(() => {
        stage = "page";
        pageHighlight = activePageIndex;
        itemHighlight = 0;
      });
    } else {
      dismiss("back");
    }
  }

  function rotate(delta) {
    if (!payload || !payload.ok || inputLocked || transitioning) return;
    const count = entries().length;
    if (!count) return;
    if (stage === "page") {
      pageHighlight = mod(pageHighlight + delta, count);
    } else {
      itemHighlight = mod(itemHighlight + delta, count);
    }
    render();
    touch();
  }

  function dismiss(reason) {
    if (inputLocked) return;
    inputLocked = true;
    clearTimers();
    transitioning = false;
    wheel.classList.remove("is-visible", "is-switching");
    if (invoke) {
      invoke("dismiss", { reason }).catch((error) => {
        console.error("[rotary] dismiss failed", error);
      });
    } else {
      console.warn("[rotary] dismiss requested outside Tauri:", reason);
    }
  }

  function executeCurrent() {
    if (inputLocked || transitioning) return;
    if (!payload || !payload.ok) return;
    if (stage === "page") {
      enterPage(pageHighlight);
      return;
    }
    const page = (payload.pages || [])[activePageIndex];
    const item = page && (page.items || [])[itemHighlight];
    if (!page || !item) return;
    inputLocked = true;
    clearTimers();
    transitioning = false;
    pointerDown = false;
    wheel.classList.remove("is-visible", "is-switching");
    if (invoke) {
      invoke("execute_item", { pageId: page.id, itemId: item.id }).catch((error) => {
        console.error("[rotary] execute_item failed", error);
        logInvokeError(error);
      });
    }
  }

  function logInvokeError(error) {
    // The window is already hidden by the backend; log for debugging.
    console.error("[rotary]", error);
  }

  function updateFromPointer(event) {
    if (!payload || !payload.ok || inputLocked || transitioning) return;
    const index = hitIndex(event);
    if (index === null) return;
    const count = entries().length;
    if (index >= count) return;
    if (stage === "page") {
      if (pageHighlight !== index) {
        pageHighlight = index;
        render();
      }
    } else if (itemHighlight !== index) {
      itemHighlight = index;
      render();
    }
  }

  // ---------------------------------------------------------------- input handlers
  window.addEventListener("pointerdown", (event) => {
    if (event.button === 2) {
      event.preventDefault();
      rightDownAt = performance.now();
      touch();
      if (!inputLocked && !transitioning) goBack();
      return;
    }
    if (event.button !== 0) return;
    if (!payload || !payload.ok || inputLocked || transitioning) return;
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
    if (!wasDown || !payload || !payload.ok || inputLocked || transitioning) return;
    updateFromPointer(event);
    if (stage === "page") {
      enterPage(pageHighlight);
    } else {
      executeCurrent();
    }
  });

  window.addEventListener("pointercancel", () => {
    pointerDown = false;
  });

  window.addEventListener("contextmenu", (event) => {
    event.preventDefault();
    touch();
    const now = performance.now();
    if (now - rightDownAt > 600 && !inputLocked && !transitioning) {
      goBack();
    }
  });

  window.addEventListener(
    "wheel",
    (event) => {
      event.preventDefault();
      touch();
      if (!payload || !payload.ok || inputLocked || transitioning) return;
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
      if (inputLocked || transitioning) return;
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

    if (inputLocked || transitioning) return;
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
      if (!event.repeat) {
        if (stage === "page") {
          enterPage(pageHighlight);
        } else {
          executeCurrent();
        }
      }
      return;
    }
    if (/^[1-9]$/.test(key)) {
      event.preventDefault();
      if (event.repeat) return;
      const index = Number(key) - 1;
      const count = entries().length;
      if (index >= count) return;
      if (stage === "page") {
        enterPage(index);
      } else {
        itemHighlight = index;
        render();
        executeCurrent();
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
    transitioning = false;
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
    wheel.classList.remove("is-visible", "is-switching", "error");

    pageHighlight = 0;
    activePageIndex = 0;
    itemHighlight = 0;
    stage = "page";

    if (next.ok) {
      const pages = Array.isArray(next.pages) ? next.pages : [];
      if (next.initialPage && pages.length) {
        const found = pages.findIndex((page) => page.id === next.initialPage);
        if (found >= 0) {
          pageHighlight = found;
          activePageIndex = found;
          stage = "item";
        }
      }
    }

    render();
    // Force a style flush so reopening replays the 120ms open animation.
    void wheel.offsetWidth;
    wheel.classList.add("is-visible");
    if (next.ok) {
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
