// HaramBlur System - Headless Chromium AI Engine (WebGL2 + WASM fallback)
// Copyright (C) HaramBlur System Contributors (AGPL-3.0-only)
// Derived from https://github.com/alganzory/HaramBlur (src/modules/detector.js)

const startTime = performance.now();

function getNsfwClasses(factor = 0) {
  return {
    0: { className: 'Drawing', nsfw: false, thresh: 0.5 },
    1: { className: 'Hentai', nsfw: true, thresh: 0.5 + (1 - factor) * 0.5 },
    2: { className: 'Neutral', nsfw: false, thresh: 0.5 + factor * 0.5 },
    3: { className: 'Porn', nsfw: true, thresh: 0.1 + (1 - factor) * 0.4 },
    4: { className: 'Sexy', nsfw: true, thresh: 0.1 + (1 - factor) * 0.4 },
  };
}

function containsNsfw(nsfwDetections, strictness, isVideo, categories) {
  if (!nsfwDetections || !nsfwDetections.length) return false;
  const factor = strictness * (isVideo ? 0.75 : 1);
  let highestNsfwDelta = 0;
  let highestSfwDelta = 0;
  const nsfwClasses = getNsfwClasses(factor);
  for (const det of nsfwDetections) {
    const cls = nsfwClasses[det.id];
    if (!cls) continue;
    if (cls.nsfw) {
      if (categories) {
        if (cls.className === 'Hentai' && !categories.hentai) continue;
        if (cls.className === 'Porn' && !categories.porn) continue;
        if (cls.className === 'Sexy' && !categories.sexy) continue;
      }
      highestNsfwDelta = Math.max(highestNsfwDelta, det.probability - cls.thresh);
    } else {
      highestSfwDelta = Math.max(highestSfwDelta, det.probability - cls.thresh);
    }
  }
  return highestNsfwDelta > highestSfwDelta;
}

function genderPredicate(gender, score, detectMale, detectFemale) {
  const safeScore = score ?? 0;
  const mPredicate =
    (gender === 'male' && safeScore > 0.3) ||
    (gender === 'female' && safeScore < 0.2);
  const fePredicate = gender === 'female' && safeScore > 0.25;
  if (detectMale && detectFemale) return mPredicate || fePredicate;
  if (detectMale && !detectFemale) return mPredicate;
  if (!detectMale && detectFemale) return fePredicate;
  return false;
}

function padAndClampBox(box, paddingPct, frameWidth, frameHeight) {
  const padFrac = Math.max(0, paddingPct) / 100;
  const padX = box.width * padFrac;
  const padY = box.height * padFrac;
  const x0 = Math.max(0, Math.floor(box.x - padX));
  const y0 = Math.max(0, Math.floor(box.y - padY));
  const x1 = Math.min(frameWidth, Math.ceil(box.x + box.width + padX));
  const y1 = Math.min(frameHeight, Math.ceil(box.y + box.height + padY));
  return {
    x: x0,
    y: y0,
    width: Math.max(0, x1 - x0),
    height: Math.max(0, y1 - y0),
  };
}

function probeWebGL2() {
  const canvas = document.getElementById('gl-probe');
  const gl = canvas?.getContext('webgl2');
  if (!gl) {
    return { available: false, vendor: null, renderer: null };
  }
  const dbg = gl.getExtension('WEBGL_debug_renderer_info');
  const vendor = dbg
    ? gl.getParameter(dbg.UNMASKED_VENDOR_WEBGL)
    : gl.getParameter(gl.VENDOR);
  const renderer = dbg
    ? gl.getParameter(dbg.UNMASKED_RENDERER_WEBGL)
    : gl.getParameter(gl.RENDERER);
  return { available: true, vendor: String(vendor), renderer: String(renderer) };
}

class HaramBlurRendererEngine {
  constructor() {
    this.human = null;
    this.nsfwModel = null;
    this.backend = 'unknown';
    this.webglVendor = null;
    this.webglRenderer = null;
    this.modelsLoaded = false;
  }

  async init(requestedBackend) {
    const glProbe = probeWebGL2();
    this.webglVendor = glProbe.vendor;
    this.webglRenderer = glProbe.renderer;

    let targetBackend = requestedBackend;
    if (targetBackend === 'auto') {
      targetBackend = glProbe.available ? 'humangl' : 'wasm';
    } else if (targetBackend === 'webgl2') {
      if (!glProbe.available) {
        throw new Error('WebGL2 backend requested but WebGL2 context is unavailable');
      }
      targetBackend = 'humangl';
    }

    const humanConfig = {
      modelBasePath: 'haramblur-model://human/',
      backend: targetBackend,
      wasmPath: 'haramblur-model://wasm/',
      cacheModels: false,
      cacheSensitivity: 0.9,
      warmup: 'none',
      async: true,
      filter: { enabled: false },
      face: {
        enabled: true,
        iris: { enabled: false },
        mesh: { enabled: false },
        emotion: { enabled: false },
        detector: {
          modelPath: 'blazeface.json',
          maxDetected: 10,
          minConfidence: 0.25,
        },
        description: {
          enabled: true,
          modelPath: 'faceres.json',
        },
      },
      body: { enabled: false },
      hand: { enabled: false },
      gesture: { enabled: false },
      object: { enabled: false },
    };

    this.human = new window.Human.Human(humanConfig);
    await this.human.load();
    this.human.tf.enableProdMode();
    this.backend = this.human.tf.getBackend() || targetBackend;

    // Warmup Human (exact upstream pattern)
    const warmupFace = this.human.tf.zeros([1, 224, 224, 3]);
    await this.human.detect(warmupFace);
    this.human.tf.dispose(warmupFace);

    // Load NSFWJS GraphModel directly from local verified storage
    this.nsfwModel = await this.human.tf.loadGraphModel(
      'haramblur-model://nsfwjs/model.json',
    );
    const warmupNsfw = this.human.tf.zeros([1, 224, 224, 3]);
    const warmupOut = await this.nsfwModel.predict(warmupNsfw);
    this.human.tf.dispose([warmupNsfw, warmupOut]);

    this.modelsLoaded = true;
  }

  async classifyNsfwCrop(frameTensor, crop, config) {
    const tf = this.human.tf;
    const t0 = performance.now();
    const tensorsToDispose = [];
    try {
      let sourceTensor = frameTensor;
      if (
        crop.x !== 0 ||
        crop.y !== 0 ||
        crop.width !== frameTensor.shape[1] ||
        crop.height !== frameTensor.shape[0]
      ) {
        const sliced = tf.slice(
          frameTensor,
          [crop.y, crop.x, 0],
          [crop.height, crop.width, 3],
        );
        tensorsToDispose.push(sliced);
        sourceTensor = sliced;
      }

      const resized = tf.image.resizeNearestNeighbor(sourceTensor, [224, 224]);
      tensorsToDispose.push(resized);
      const expanded = tf.expandDims(resized, 0);
      tensorsToDispose.push(expanded);
      const scalar = tf.scalar(255);
      tensorsToDispose.push(scalar);
      const normalized = tf.div(expanded, scalar);
      tensorsToDispose.push(normalized);

      const logits = await this.nsfwModel.predict(normalized);
      tensorsToDispose.push(logits);
      const values = await logits.data();

      const indexed = [];
      for (let i = 0; i < values.length; i++) {
        indexed.push({ id: i, probability: values[i] });
      }
      indexed.sort((a, b) => b.probability - a.probability);
      const classes = getNsfwClasses();
      const topClasses = indexed.slice(0, 3).map((item) => ({
        id: item.id,
        className: classes[item.id].className,
        probability: item.probability,
      }));

      const isNsfw = containsNsfw(
        topClasses,
        config.strictness,
        config.isVideo,
        config.nsfwCategories,
      );

      return {
        cropId: crop.id,
        region: crop,
        isNsfw,
        topClasses,
        inferenceMs: performance.now() - t0,
      };
    } finally {
      tf.dispose(tensorsToDispose);
    }
  }

  extractFacesFromResult(res, offsetX, offsetY, frameWidth, frameHeight, config) {
    const out = [];
    if (!res?.face?.length) return out;
    for (const f of res.face) {
      const age = f.age ?? 0;
      const boxScore = f.boxScore ?? f.score ?? 1;
      if (boxScore < (config.confidenceThreshold ?? 0.25)) continue;
      if (age <= (config.minFaceAge ?? 20)) continue;
      if (
        !genderPredicate(
          f.gender,
          f.genderScore,
          config.blurMale,
          config.blurFemale,
        )
      ) {
        continue;
      }
      const [rx, ry, rw, rh] = f.box;
      const x = Math.max(0, Math.floor(rx + offsetX));
      const y = Math.max(0, Math.floor(ry + offsetY));
      const width = Math.max(0, Math.min(frameWidth - x, Math.ceil(rw)));
      const height = Math.max(0, Math.min(frameHeight - y, Math.ceil(rh)));
      if (width === 0 || height === 0) continue;
      const box = { x, y, width, height };
      const paddedBox = padAndClampBox(
        box,
        config.faceBoxPaddingPct ?? 15,
        frameWidth,
        frameHeight,
      );
      out.push({
        box,
        paddedBox,
        age,
        gender:
          f.gender === 'male' || f.gender === 'female'
            ? f.gender
            : 'unknown',
        genderScore: f.genderScore ?? 0,
        boxScore,
      });
    }
    return out;
  }

  async detectFrame(header, rgbBuffer) {
    const tf = this.human.tf;
    const totalStart = performance.now();
    const { frameWidth, frameHeight, crops, config, requestId } = header;

    const frameTensor = tf.tensor3d(
      new Int32Array(rgbBuffer),
      [frameHeight, frameWidth, 3],
      'int32',
    );

    try {
      let faces = [];
      let faceInferenceMs = 0;

      if (config.blurFemale || config.blurMale) {
        const f0 = performance.now();
        const detectOpts = {
          face: {
            enabled: true,
            detector: {
              maxDetected: Math.max(config.maxFaces ?? 10, 15),
              minConfidence: config.confidenceThreshold ?? 0.25,
            },
          },
        };

        // 1. Full-frame pass for large faces / videos
        const fullRes = await this.human.detect(frameTensor, detectOpts);
        faces.push(
          ...this.extractFacesFromResult(fullRes, 0, 0, frameWidth, frameHeight, config),
        );

        // 2. Tile/crop passes so smaller faces (e.g. browser thumbnails) are not squashed
        if (crops && crops.length > 0) {
          for (const crop of crops) {
            if (crop.width < 64 || crop.height < 64) continue;
            if (crop.width === frameWidth && crop.height === frameHeight) continue;
            const cropTensor = tf.slice(
              frameTensor,
              [crop.y, crop.x, 0],
              [crop.height, crop.width, 3],
            );
            try {
              const cropRes = await this.human.detect(cropTensor, detectOpts);
              faces.push(
                ...this.extractFacesFromResult(
                  cropRes,
                  crop.x,
                  crop.y,
                  frameWidth,
                  frameHeight,
                  config,
                ),
              );
            } finally {
              tf.dispose(cropTensor);
            }
          }
        }
        faceInferenceMs = performance.now() - f0;
      }

      const nsfwCrops = [];
      if (config.blurNsfw) {
        const targetCrops =
          crops && crops.length > 0
            ? crops
            : [{ id: 'full', x: 0, y: 0, width: frameWidth, height: frameHeight }];

        for (const crop of targetCrops) {
          const result = await this.classifyNsfwCrop(frameTensor, crop, config);
          nsfwCrops.push(result);
        }
      }

      const mem = tf.memory();
      return {
        type: 'detect_frame_result',
        requestId,
        faces,
        nsfwCrops,
        faceInferenceMs,
        totalInferenceMs: performance.now() - totalStart,
        numTensors: mem.numTensors,
        numBytes: mem.numBytes,
      };
    } finally {
      tf.dispose(frameTensor);
    }
  }

  getHealth() {
    const mem = this.human?.tf?.memory?.() ?? { numTensors: 0, numBytes: 0 };
    return {
      backend: this.backend,
      webglVendor: this.webglVendor,
      webglRenderer: this.webglRenderer,
      modelsLoaded: this.modelsLoaded,
      offlineLocked: true,
      blockedExternalRequests: 0,
      numTensors: mem.numTensors,
      numBytes: mem.numBytes,
      uptimeMs: Math.round(performance.now() - startTime),
    };
  }
}

(async () => {
  const engine = new HaramBlurRendererEngine();
  try {
    const cfg = await window.haramblurWorker.getConfig();
    await engine.init(cfg.backend || 'auto');

    window.haramblurWorker.onCommand(async ({ replyChannel, header, payload }) => {
      try {
        if (header.type === 'health') {
          window.haramblurWorker.sendCommandResult(replyChannel, {
            type: 'health_result',
            requestId: header.requestId,
            health: engine.getHealth(),
          });
        } else if (header.type === 'detect_frame') {
          const result = await engine.detectFrame(header, payload);
          window.haramblurWorker.sendCommandResult(replyChannel, result);
        } else {
          window.haramblurWorker.sendCommandResult(replyChannel, {
            type: 'error',
            requestId: header.requestId,
            message: `Unknown command: ${header.type}`,
          });
        }
      } catch (err) {
        window.haramblurWorker.sendCommandResult(replyChannel, {
          type: 'error',
          requestId: header.requestId,
          message: err?.stack || String(err),
        });
      }
    });

    window.haramblurWorker.notifyReady(engine.getHealth());
  } catch (err) {
    window.haramblurWorker.notifyInitError(err?.stack || String(err));
  }
})();
