(() => {
  const script = document.currentScript;
  const version = script.dataset.grapharchVersion;
  let events;
  let notice;

  const show = (heading, message) => {
    if (!notice) {
      notice = document.createElement("div");
      notice.setAttribute("role", "status");
      notice.attachShadow({ mode: "open" });
      document.body.append(notice);
    }
    const box = document.createElement("div");
    box.style.cssText =
      "position:fixed;z-index:2147483647;right:1rem;bottom:1rem;" +
      "max-width:min(44rem,calc(100vw - 2rem));max-height:60vh;overflow:auto;" +
      "box-sizing:border-box;padding:.6rem .9rem;border-radius:.5rem;" +
      "font:14px/1.45 system-ui,sans-serif;color:#fff;" +
      "box-shadow:0 4px 20px #0006;background:" +
      (message ? "#8f1d1d" : "#26323f");
    const title = document.createElement("strong");
    title.textContent = heading;
    box.append(title);
    if (message) {
      const detail = document.createElement("pre");
      detail.style.cssText =
        "margin:.5rem 0 0;white-space:pre-wrap;overflow-wrap:anywhere;" +
        "font:12px/1.45 ui-monospace,monospace";
      detail.textContent = message;
      box.append(detail);
    }
    notice.shadowRoot.replaceChildren(box);
  };

  const hide = () => {
    notice?.remove();
    notice = undefined;
  };

  // The page shown until a build completes says itself how the build goes.
  const waiting = document.querySelector("[data-grapharch-waiting]");
  const wait = ({ heading, detail }, message) => {
    document.title = `${heading} · GraphArch`;
    waiting.querySelector("h1").textContent = heading;
    waiting.querySelector("p").textContent = detail;
    const error = waiting.querySelector("pre");
    error.textContent = message ?? "";
    error.hidden = !message;
  };

  const receive = ({ data }) => {
    const status = JSON.parse(data);
    if (status.version !== version) {
      location.reload();
    } else if (waiting && status.waiting) {
      wait(status.waiting, status.message);
    } else if (status.state === "failed") {
      show("The build failed; this is the last good version.", status.message);
    } else if (status.state === "building") {
      show("Rebuilding…");
    } else {
      hide();
    }
  };

  // Browsers allow six connections to one server over HTTP/1.1, so only a
  // visible page keeps one; a hidden page catches up when it is shown.
  const connect = () => {
    if (document.hidden) {
      events?.close();
      events = undefined;
    } else if (!events) {
      events = new EventSource(script.dataset.grapharchEvents);
      events.onmessage = receive;
    }
  };
  document.addEventListener("visibilitychange", connect);
  // A page kept for the back button must not hold its connection.
  window.addEventListener("pagehide", () => {
    events?.close();
    events = undefined;
  });
  window.addEventListener("pageshow", connect);
  connect();
})();
