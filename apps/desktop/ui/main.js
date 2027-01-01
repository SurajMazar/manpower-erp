const form = document.getElementById("form"), field = document.getElementById("address"), error = document.getElementById("error"), button = form.querySelector("button");
form.addEventListener("submit", async (e) => {
  e.preventDefault(); error.textContent = ""; field.removeAttribute("aria-invalid"); button.disabled = true;
  try { await window.__TAURI__.core.invoke("connect", { address: field.value }); }
  catch (x) { error.textContent = typeof x === "string" ? x : "This did not work. Try again"; field.setAttribute("aria-invalid", "true"); field.focus(); button.disabled = false; }
});
