// Gives a picture that the page can see as a circle: its pixels in hexadecimal, or nothing if it
// takes too long or the site does not share it.
(async (address, side) => {
  const image = new Image();
  if (!address.startsWith("blob:")) image.crossOrigin = "anonymous";
  const loaded = new Promise((done, failed) => {
    image.onload = done;
    image.onerror = failed;
    setTimeout(failed, 1500);
  });
  image.src = address;
  try {
    await loaded;
    const context = new OffscreenCanvas(side, side).getContext("2d");
    context.imageSmoothingQuality = "high";
    context.arc(side / 2, side / 2, side / 2, 0, 2 * Math.PI);
    context.clip();
    const scale = side / Math.min(image.naturalWidth, image.naturalHeight);
    const [width, height] = [image.naturalWidth * scale, image.naturalHeight * scale];
    context.drawImage(image, (side - width) / 2, (side - height) / 2, width, height);
    const { data } = context.getImageData(0, 0, side, side);
    return Array.from(data, (byte) => byte.toString(16).padStart(2, "0")).join("");
  } catch {
    return "";
  }
})
