// Fixture observer: count assignments on the original node even after it is detached.
(() => {
  const original = document.querySelector("input[type=password]");
  const search = document.querySelector("input[type=search]");
  const writes = window.fixtureWrites = { original: 0, replacement: 0, search: 0 };
  const descriptor = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value");
  Object.defineProperty(HTMLInputElement.prototype, "value", {
    ...descriptor,
    set(value) {
      if (value === __MARKER__) {
        if (this === original) writes.original++;
        else if (this === search) writes.search++;
        else writes.replacement++;
      }
      descriptor.set.call(this, value);
    }
  });
  return true;
})()
