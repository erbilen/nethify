// node --test browser/profile-links.test.cjs
const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

function read(file) {
  return fs.readFileSync(path.join(__dirname, "profile-links", file), "utf8");
}

const base = "chrome-extension://test/";
const manifest = JSON.parse(read("manifest.json"));
let rule;
vm.runInNewContext(read(manifest.background.service_worker), {
  chrome: {
    runtime: { onInstalled: { addListener: f => f() }, getURL: name => base + name },
    declarativeNetRequest: { updateDynamicRules: update => { [rule] = update.addRules; } }
  }
});

function open(url) {
  const match = new RegExp(rule.condition.regexFilter).exec(url);
  if (!match) return null;
  const redirect = rule.action.redirect.regexSubstitution.replace(/\\(\d)/g, (_, i) => match[i]);
  const elements = { open: {hidden: true}, name: {} };
  let target;
  vm.runInNewContext(read("profile.js"), {
    document: { getElementById: id => elements[id] },
    location: { hash: new URL(redirect).hash, replace: value => { target = value; } }
  });
  if (target) {
    assert.equal(elements.open.hidden, false);
    assert.equal(elements.open.href, target);
  }
  return target;
}

test("profile URLs keep the user ID, dropping language, tracking and fragment", () => {
  assert.equal(rule.condition.resourceTypes.join(), "main_frame");
  assert.equal(open("https://open.spotify.com/user/test.1?si=abc"), "nethify://user/test.1");
  assert.equal(open("https://open.spotify.com/intl-tr/user/%C3%87a%C4%9Fr%C4%B1/"), "nethify://user/%C3%87a%C4%9Fr%C4%B1");
});

test("unrelated pages and malformed IDs cannot launch the app", () => {
  for (const part of ["track/a", "album/a", "artist/a", "user/a/playlist/b", "user/", "user/a%2Fb", "user/%00", "user/%5C", "user/%FF", "user/.."]) {
    assert.ok(!open("https://open.spotify.com/" + part), part);
  }
  assert.ok(!open("https://open.spotify.com.example.org/user/a"));
});
