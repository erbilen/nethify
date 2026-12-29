// Redirect only top-level profile visits, before the web player launches Spotify.
// Dynamic rules persist across restarts. The extension ID depends on the installation.
chrome.runtime.onInstalled.addListener(() => {
  chrome.declarativeNetRequest.updateDynamicRules({
    removeRuleIds: [1],
    addRules: [{
      id: 1,
      action: {
        type: "redirect",
        redirect: { regexSubstitution: chrome.runtime.getURL("profile.html") + "#\\2" }
      },
      condition: {
        resourceTypes: ["main_frame"],
        regexFilter: "^https://open\\.spotify\\.com/(intl-[a-zA-Z-]+/)?user/([^/?#]+)/?(\\?.*)?$"
      }
    }]
  });
});
