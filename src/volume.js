// Runs in every page and frame before their own scripts. WebView2 can mute a page but has no
// volume, so this scales what the page plays. The page still reads the volume it asked for.
(volume) => {
  const MESSAGE = "lente-volume";

  // Weak, so the page can still free what it no longer uses.
  const things = new Map();
  const remember = (thing, apply) => {
    for (const [reference] of things) {
      const known = reference.deref();
      if (known === thing) return;
      if (!known) things.delete(reference);
    }
    things.set(new WeakRef(thing), apply);
  };

  // Audio and video elements.
  const media = HTMLMediaElement.prototype;
  const { get, set, ...rest } = Object.getOwnPropertyDescriptor(media, "volume");
  const asked = new WeakMap();
  // Their sound comes out through an audio context, which is scaled below.
  const routed = new WeakSet();
  const scale = (element) => {
    if (!asked.has(element)) asked.set(element, get.call(element));
    const value = asked.get(element) * (routed.has(element) ? 1 : volume);
    if (get.call(element) !== value) set.call(element, value);
  };
  const track = (element) => {
    remember(element, scale);
    scale(element);
  };
  Object.defineProperty(media, "volume", {
    ...rest,
    get() {
      return asked.get(this) ?? get.call(this);
    },
    set(value) {
      const number = Number(value);
      // The browser reports what is not a volume.
      if (!(number >= 0 && number <= 1)) return set.call(this, value);
      asked.set(this, number);
      track(this);
    },
  });
  const { play } = media;
  media.play = {
    play() {
      if (this instanceof HTMLMediaElement) track(this);
      return play.call(this);
    },
  }.play;
  // Those that start without a call to play.
  for (const event of ["loadstart", "loadedmetadata", "play"]) {
    addEventListener(event, ({ target }) => target instanceof HTMLMediaElement && track(target), true);
  }

  // Audio contexts: a gain goes right before the output.
  const node = AudioNode.prototype;
  const { connect, disconnect } = node;
  const outputs = new WeakMap();
  const scaleOutput = (gain) => {
    gain.gain.value = volume;
  };
  const outputOf = (destination) => {
    let gain = outputs.get(destination);
    if (!gain) {
      gain = new GainNode(destination.context);
      connect.call(gain, destination);
      outputs.set(destination, gain);
      remember(gain, scaleOutput);
      scaleOutput(gain);
    }
    return gain;
  };
  // An offline context makes a recording, which must keep its volume.
  const isOutput = (target) =>
    target instanceof AudioDestinationNode && !(target.context instanceof OfflineAudioContext);
  Object.assign(node, {
    connect(target, ...ports) {
      if (!isOutput(target) || this.context !== target.context) {
        return connect.call(this, target, ...ports);
      }
      connect.call(this, outputOf(target), ...ports);
      return target;
    },
    disconnect(...ports) {
      if (isOutput(ports[0])) ports[0] = outputOf(ports[0]);
      return disconnect.apply(this, ports);
    },
  });
  const route = (element) => {
    routed.add(element);
    track(element);
  };
  const { createMediaElementSource } = AudioContext.prototype;
  AudioContext.prototype.createMediaElementSource = {
    createMediaElementSource(element) {
      const source = createMediaElementSource.call(this, element);
      route(element);
      return source;
    },
  }.createMediaElementSource;
  window.MediaElementAudioSourceNode = new Proxy(MediaElementAudioSourceNode, {
    construct(target, values, created) {
      const source = Reflect.construct(target, values, created);
      route(source.mediaElement);
      return source;
    },
  });

  // Lente tells the page a new volume, and each frame tells the ones inside.
  addEventListener(
    "message",
    (event) => {
      if (event.data?.[0] !== MESSAGE) return;
      // The page must not see it.
      event.stopImmediatePropagation();
      if (event.source !== window && event.source !== parent) return;
      volume = Math.min(Math.max(Number(event.data[1]) || 0, 0), 1);
      for (const [reference, apply] of things) {
        const thing = reference.deref();
        if (thing) apply(thing);
      }
      for (let index = 0; index < frames.length; index++) {
        frames[index].postMessage(event.data, "*");
      }
    },
    true,
  );
}
