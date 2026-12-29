function profile() {
  let user;
  try {
    user = decodeURIComponent(location.hash.slice(1));
  } catch {
    return;
  }
  if (!user || user === "." || user === ".." || /[\s\x00-\x1f\x7f\\/:?#%]/u.test(user)) return;

  const link = document.getElementById("open");
  const target = "nethify://user/" + encodeURIComponent(user);
  if (target.length > 2048) return;
  document.getElementById("name").textContent = user;
  link.href = target;
  link.hidden = false;
  // Browsers may require a separate user gesture to launch a native app.
  location.replace(target);
}

profile();
