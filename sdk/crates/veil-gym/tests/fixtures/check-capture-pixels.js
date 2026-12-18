async (png, expectedText) => {
  const image = new Image();
  image.src = "data:image/png;base64," + png;
  await image.decode();
  if (image.width !== 480 || image.height !== 28) return null;
  const pixels = draw => {
    const canvas = document.createElement("canvas");
    canvas.width = image.width;
    canvas.height = image.height;
    const ctx = canvas.getContext("2d", {alpha: false});
    draw(ctx);
    return ctx.getImageData(0, 0, canvas.width, canvas.height).data;
  };
  const actual = pixels(ctx => ctx.drawImage(image, 0, 0));
  const expected = pixels(ctx => {
    ctx.fillStyle = "white";
    ctx.fillRect(0, 0, image.width, image.height);
    ctx.fillStyle = "black";
    ctx.font = "14px monospace";
    ctx.fillText(expectedText, 2, 19);
  });
  if ((expectedText && !expected.includes(0)) || !actual.every((byte, i) => byte === expected[i])) return null;
  const digest = await crypto.subtle.digest("SHA-256", actual);
  return Array.from(new Uint8Array(digest), byte => byte.toString(16).padStart(2, "0")).join("");
}
