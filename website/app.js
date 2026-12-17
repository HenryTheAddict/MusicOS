const root = document.documentElement;
const darkQuery = matchMedia("(prefers-color-scheme: dark)");
const motionQuery = matchMedia("(prefers-reduced-motion: reduce)");
const theme = document.querySelector("#theme-toggle");
const motion = document.querySelector("#motion-toggle");

function readPreference(key) {
  try { return localStorage.getItem(`musicos-${key}`); }
  catch { return null; }
}

function savePreference(key, value) {
  try { localStorage.setItem(`musicos-${key}`, value); }
  catch { return; }
}

function darkMode() {
  return root.dataset.theme ? root.dataset.theme === "dark" : darkQuery.matches;
}

function updateTheme() {
  theme.setAttribute("aria-label", `Switch to ${darkMode() ? "Light" : "Dark"} mode`);
}

function updateMotion() {
  motion.setAttribute("aria-pressed", String(motionQuery.matches || root.dataset.motion === "reduced"));
  motion.disabled = motionQuery.matches;
  motion.title = motionQuery.matches ? "Reduced Motion is enabled by your system" : "";
}

const savedTheme = readPreference("theme");
if (savedTheme === "light" || savedTheme === "dark") root.dataset.theme = savedTheme;
if (readPreference("motion") === "reduced") root.dataset.motion = "reduced";
updateTheme();
updateMotion();
darkQuery.addEventListener("change", updateTheme);
motionQuery.addEventListener("change", updateMotion);

theme.addEventListener("click", () => {
  root.dataset.theme = darkMode() ? "light" : "dark";
  savePreference("theme", root.dataset.theme);
  updateTheme();
});

motion.addEventListener("click", () => {
  root.dataset.motion = root.dataset.motion === "reduced" ? "system" : "reduced";
  savePreference("motion", root.dataset.motion);
  updateMotion();
});

const filters = document.querySelector("#gallery-filters");
const categories = [...filters.querySelectorAll("button")];
const images = [...document.querySelectorAll(".gallery-item")];
const lightbox = document.querySelector("#lightbox");
const lightboxTitle = document.querySelector("#lightbox-title");
const lightboxImage = document.querySelector("#lightbox-image");
const previous = document.querySelector("#gallery-prev");
const next = document.querySelector("#gallery-next");
let activeImages = images;
let index = 0;

categories.forEach((button, position) => button.addEventListener("click", () => {
  const category = button.dataset.category;
  activeImages = images.filter(image => {
    image.hidden = category !== "all" && image.dataset.category !== category;
    return !image.hidden;
  });
  categories.forEach(candidate => candidate.setAttribute("aria-pressed", String(candidate === button)));
  filters.style.setProperty("--segment", position);
}));

function renderScreenshot() {
  const current = activeImages[index];
  lightboxTitle.textContent = current.querySelector("strong").textContent;
  lightboxImage.alt = current.querySelector("img").alt;
  lightboxImage.src = current.href;
  document.querySelector("#gallery-position").textContent = `${index + 1} of ${activeImages.length}`;
  previous.disabled = next.disabled = activeImages.length <= 1;
}

function step(offset) {
  index = (index + offset + activeImages.length) % activeImages.length;
  renderScreenshot();
}

images.forEach(image => image.addEventListener("click", event => {
  if (event.ctrlKey || event.metaKey || event.shiftKey || event.altKey) return;
  event.preventDefault();
  index = activeImages.indexOf(image);
  renderScreenshot();
  lightbox.showModal();
}));
previous.addEventListener("click", () => step(-1));
next.addEventListener("click", () => step(1));
lightbox.addEventListener("keydown", event => {
  if (event.key !== "ArrowLeft" && event.key !== "ArrowRight") return;
  event.preventDefault();
  step(event.key === "ArrowLeft" ? -1 : 1);
});
