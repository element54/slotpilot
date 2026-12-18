// Only in the development version of the online handbook (the build of
// main at /dev/ on GitHub Pages), never in a release's or the one the
// service serves: packaging/pages.sh adds this file to that build with
// MDBOOK_OUTPUT__HTML__ADDITIONAL_JS. It puts a notice at the top of every
// page and, once a release has been published beside it (/latest/), links
// to the same page there, or to its start if that page does not exist.
(function () {
  'use strict';
  const main = document.querySelector('main');
  if (!main) return;
  const notice = document.createElement('div');
  notice.className = 'dev-notice';
  notice.setAttribute('role', 'note');
  const title = document.createElement('strong');
  title.textContent = 'Development version.';
  notice.append(
    title,
    ' This handbook is built from the latest commit and may describe what no release has yet.',
  );
  main.prepend(notice);

  // This file is <version>/online/dev-notice-<hash>.js.
  const version = new URL('../', document.currentScript.src).href;
  const latest = new URL('../latest/', version).href;
  const page = location.href.startsWith(version)
    ? latest + location.href.slice(version.length).replace(/[?#].*$/, '')
    : latest;
  const exists = (url) =>
    fetch(url, { method: 'HEAD' }).then(
      (answer) => answer.ok,
      () => false,
    );
  exists(page)
    .then((found) => (found ? page : exists(latest).then((there) => (there ? latest : null))))
    .then((target) => {
      if (!target) return;
      const link = document.createElement('a');
      link.href = target;
      link.textContent = 'the latest release';
      notice.append(' See the handbook of ', link, '.');
    });
})();
