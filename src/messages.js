// Runs in every page before its own scripts. WebView2 hands over the notifications of a page, but
// not those a page shows through its service worker, so they become the first kind.
(() => {
  const { prototype } = window.ServiceWorkerRegistration ?? {};
  if (!prototype?.showNotification || !window.Notification) return;
  prototype.showNotification = {
    async showNotification(title, { actions, ...options } = {}) {
      if (Notification.permission !== "granted") {
        throw new TypeError("No notification permission has been granted for this origin.");
      }
      new Notification(title, options);
    },
  }.showNotification;
})();
