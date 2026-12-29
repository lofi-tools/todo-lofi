const id = await dioxus.recv();
const panel = document.getElementById(id);
const trigger = document.getElementById(id + "-trigger");
const menu = panel.getAttribute("role") === "menu";
const items = () => Array.from(panel.querySelectorAll('[role="menuitem"]'));
let last = false;

function position() {
  const anchor = trigger.getBoundingClientRect();
  const width = panel.offsetWidth;
  const height = panel.offsetHeight;
  const below = anchor.bottom + 6;
  const above = anchor.top - height - 6;
  const top = below + height > innerHeight - 8 && above >= 8 ? above : below;
  panel.style.left =
    Math.max(8, Math.min(anchor.left, innerWidth - width - 8)) + "px";
  panel.style.top = Math.max(8, Math.min(top, innerHeight - height - 8)) + "px";
}

panel.addEventListener("beforetoggle", (event) => {
  if (event.newState === "open") trigger.focus({ preventScroll: true });
});
panel.addEventListener("toggle", () => {
  if (!panel.matches(":popover-open")) {
    last = false;
    return;
  }
  const controller = new AbortController();
  const options = { signal: controller.signal, capture: true };
  window.addEventListener("resize", position, options);
  document.addEventListener("scroll", position, options);
  panel.addEventListener("beforetoggle", () => controller.abort(), {
    once: true,
  });
  position();
  const target = menu
    ? items().at(last ? -1 : 0)
    : panel.querySelector("button");
  target?.focus({ preventScroll: true });
});
panel.addEventListener("focusout", (event) => {
  if (
    event.relatedTarget &&
    !panel.contains(event.relatedTarget) &&
    event.relatedTarget !== trigger
  ) {
    panel.hidePopover();
  }
});

if (menu) {
  trigger.addEventListener("keydown", (event) => {
    if (!["ArrowDown", "ArrowUp"].includes(event.key)) return;
    event.preventDefault();
    last = event.key === "ArrowUp";
    trigger.click();
  });
  panel.addEventListener("click", (event) => {
    if (event.target.closest('[role="menuitem"]')) {
      panel.hidePopover();
      trigger.focus({ preventScroll: true });
    }
  });
  panel.addEventListener("keydown", (event) => {
    const choices = items();
    const index = choices.indexOf(event.target);
    if (index < 0) return;
    let next;
    switch (event.key) {
      case "Home":
        next = 0;
        break;
      case "End":
        next = choices.length - 1;
        break;
      case "ArrowUp":
        next = (index + choices.length - 1) % choices.length;
        break;
      case "ArrowDown":
        next = (index + 1) % choices.length;
        break;
      case "Tab":
        panel.hidePopover();
        trigger.focus();
        return;
      default:
        return;
    }
    event.preventDefault();
    choices[next].focus();
  });
}
return null;
