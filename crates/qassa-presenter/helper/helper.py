#!/usr/bin/env python3
# Qassa's presenter helper: moves the lips in a video to match new words
# (MuseTalk 1.5, MIT licence, https://github.com/TMElyralab/MuseTalk), on the
# user's own computer. Qassa installs it with its own Python into its app-data
# folder and talks to it over stdin/stdout, one JSON object per line
# (protocol version 1, see crates/qassa-presenter/src/protocol.rs):
#
#   Qassa -> helper   {"v":1,"type":"lipSync","id":..,"video":..,"from":s,"to":s,
#                       "audio":wav,"out":mp4,"width":w,"height":h,
#                       "faces":[{"t":s,"rect":[left,top,w,h]|null},..]}
#                     {"v":1,"type":"photo",..}   (not in this pack yet)
#                     {"v":1,"type":"cancel","id":..}  {"v":1,"type":"quit"}
#   helper -> Qassa   {"v":1,"type":"ready","version":..,"device":..,"modes":[..]}
#                     {"v":1,"type":"progress","id":..,"stage":..,"progress":0..1}
#                     {"v":1,"type":"done","id":..,"out":..}
#                     {"v":1,"type":"error","id":..,"code":..,"message":..}
#                     {"v":1,"type":"log","message":..}
#
# Faces come from Qassa (its own face finder), so no pose model is needed
# here. The mouth is blended back with a soft mask over the lower half of
# the face instead of MuseTalk's face-parsing model.
#
# This file is part of Qassa (GPL-3.0-or-later). The MuseTalk inference
# steps below follow MuseTalk's own scripts (MIT, Copyright (c) 2024 Tencent
# Music Entertainment Group).
#
# `--fake` answers every job without any model (the output is the input
# stretch, copied with the ffmpeg command), to test the protocol.

import json
import math
import os
import queue
import subprocess
import sys
import threading
import traceback

PROTOCOL = 1
VERSION = "1.10.0"

_out_lock = threading.Lock()


def send(kind, **fields):
    msg = {"v": PROTOCOL, "type": kind}
    msg.update(fields)
    line = json.dumps(msg, ensure_ascii=False)
    with _out_lock:
        sys.stdout.write(line + "\n")
        sys.stdout.flush()


class Cancelled(Exception):
    pass


class JobError(Exception):
    def __init__(self, code, message):
        super().__init__(message)
        self.code = code


class Inbox:
    """Reads stdin on its own thread, so a cancel arrives while a job runs."""

    def __init__(self):
        self.jobs = queue.Queue()
        self.cancelled = set()
        self.lock = threading.Lock()
        threading.Thread(target=self._read, daemon=True).start()

    def _read(self):
        for line in sys.stdin:
            line = line.strip()
            if not line:
                continue
            try:
                msg = json.loads(line)
            except ValueError:
                send("error", id=None, code="badJob", message="not JSON")
                continue
            if msg.get("v") != PROTOCOL:
                send("error", id=msg.get("id"), code="version", message="protocol %r, helper speaks %d" % (msg.get("v"), PROTOCOL))
                continue
            if msg.get("type") == "cancel":
                with self.lock:
                    self.cancelled.add(msg.get("id"))
            else:
                self.jobs.put(msg)
        self.jobs.put({"type": "quit"})

    def is_cancelled(self, job_id):
        with self.lock:
            return job_id in self.cancelled


def progress(inbox, job_id, stage, value):
    if inbox.is_cancelled(job_id):
        raise Cancelled()
    send("progress", id=job_id, stage=stage, progress=round(max(0.0, min(1.0, value)), 4))


# ---- Without models (tests) ----


class FakeBackend:
    device = "fake"
    modes = ["lipSync", "photo"]

    def lip_sync(self, job, inbox):
        for i in range(5):
            progress(inbox, job["id"], "frames", i / 5)
        args = ["ffmpeg", "-y", "-loglevel", "error", "-ss", str(job["from"]), "-to", str(job["to"]), "-i", job["video"], "-an", "-pix_fmt", "yuv420p", job["out"]]
        if subprocess.run(args).returncode != 0:
            raise JobError("failed", "ffmpeg could not copy the stretch")
        progress(inbox, job["id"], "write", 1.0)

    def photo(self, job, inbox):
        progress(inbox, job["id"], "frames", 0.5)
        seconds = wav_seconds(job["audio"])
        args = ["ffmpeg", "-y", "-loglevel", "error", "-loop", "1", "-i", job["image"], "-t", "%.3f" % seconds, "-r", str(job.get("fps", 25)),
                "-vf", "scale=trunc(iw/2)*2:trunc(ih/2)*2,format=yuv420p", job["out"]]
        if subprocess.run(args).returncode != 0:
            raise JobError("failed", "ffmpeg could not make the video")
        progress(inbox, job["id"], "write", 1.0)


def wav_seconds(path):
    import wave
    with wave.open(path, "rb") as w:
        return w.getnframes() / float(w.getframerate())


# ---- MuseTalk 1.5 ----


class MuseTalk:
    modes = ["lipSync"]

    def __init__(self, models, device_wish):
        import torch
        self.torch = torch
        self.models = models
        if device_wish not in ("auto", "cuda", "rocm", "mps", "cpu"):
            device_wish = "auto"
        if torch.cuda.is_available() and device_wish in ("auto", "cuda", "rocm"):
            self.device = "rocm" if getattr(torch.version, "hip", None) else "cuda"
            self.torch_device = torch.device("cuda")
        elif getattr(torch.backends, "mps", None) is not None and torch.backends.mps.is_available() and device_wish in ("auto", "mps"):
            self.device = "mps"
            self.torch_device = torch.device("mps")
        else:
            self.device = "cpu"
            self.torch_device = torch.device("cpu")
        self.dtype = torch.float32 if self.device == "cpu" else torch.float16
        self.loaded = False

    def need(self, *parts):
        path = os.path.join(self.models, *parts)
        if not os.path.exists(path):
            raise JobError("noModel", "missing " + os.path.join(*parts))
        return path

    def load(self):
        if self.loaded:
            return
        import torch
        from diffusers import AutoencoderKL, UNet2DConditionModel
        from transformers import AutoFeatureExtractor, WhisperModel

        dev, dt = self.torch_device, self.dtype
        self.vae = AutoencoderKL.from_pretrained(self.need("sd-vae")).to(dev, dt).eval()
        with open(self.need("musetalkV15", "musetalk.json")) as f:
            config = json.load(f)
        unet = UNet2DConditionModel(**config)
        state = torch.load(self.need("musetalkV15", "unet.pth"), map_location="cpu", weights_only=True)
        unet.load_state_dict(state)
        self.unet = unet.to(dev, dt).eval()
        self.whisper = WhisperModel.from_pretrained(self.need("whisper")).to(dev, dt).eval()
        self.whisper.requires_grad_(False)
        self.features = AutoFeatureExtractor.from_pretrained(self.need("whisper"))
        self.pe = positional_encoding(384, 5000).to(dev, dt)
        self.loaded = True

    # Audio: whisper-tiny's hidden states, ten audio steps per video frame.
    def audio_prompts(self, wav, fps, frames):
        import librosa
        torch = self.torch
        pcm, sr = librosa.load(wav, sr=16000)
        segment = 30 * sr
        feats = []
        with torch.no_grad():
            for i in range(0, max(1, len(pcm)), segment):
                x = self.features(pcm[i:i + segment], return_tensors="pt", sampling_rate=sr).input_features
                hidden = self.whisper.encoder(x.to(self.torch_device, self.dtype), output_hidden_states=True).hidden_states
                feats.append(torch.stack(hidden, dim=2))
        whisper = torch.cat(feats, dim=1)
        per_frame = 50.0 / fps
        whisper = whisper[:, :int(math.floor(len(pcm) / sr * 50))]
        pad = int(math.ceil(per_frame))
        left, right = 2, 2
        width = 2 * (left + right + 1)
        whisper = torch.cat([torch.zeros_like(whisper[:, :1]).repeat(1, pad * left, 1, 1), whisper,
                             torch.zeros_like(whisper[:, :1]).repeat(1, pad * 3 * right + width, 1, 1)], 1)
        out = []
        for i in range(frames):
            a = int(math.floor(i * per_frame))
            out.append(whisper[:, a:a + width])
        prompts = torch.cat(out, dim=0)
        b, c, h, w = prompts.shape
        return prompts.reshape(b, c * h, w)

    def latents_for_unet(self, crop_bgr):
        torch = self.torch
        import numpy as np
        x = crop_bgr[:, :, ::-1].astype(np.float32) / 255.0
        x = torch.from_numpy(np.ascontiguousarray(x)).permute(2, 0, 1).unsqueeze(0)
        x = (x - 0.5) / 0.5
        masked = x.clone()
        masked[:, :, x.shape[2] // 2:, :] = 0
        both = torch.cat([masked, x], dim=0).to(self.torch_device, self.dtype)
        with torch.no_grad():
            lat = self.vae.encode(both).latent_dist.sample() * self.vae.config.scaling_factor
        return torch.cat([lat[0:1], lat[1:2]], dim=1)

    def decode(self, latents):
        torch = self.torch
        with torch.no_grad():
            img = self.vae.decode(latents / self.vae.config.scaling_factor).sample
        img = (img / 2 + 0.5).clamp(0, 1).permute(0, 2, 3, 1).float().cpu().numpy()
        return (img * 255).round().astype("uint8")[..., ::-1]

    def lip_sync(self, job, inbox):
        import cv2
        import numpy as np
        torch = self.torch
        jid = job["id"]
        progress(inbox, jid, "load", 0.0)
        try:
            self.load()
        except JobError:
            raise
        except Exception as e:  # noqa: BLE001 - shown to the person as "could not load"
            raise JobError("noModel", str(e))
        progress(inbox, jid, "load", 1.0)

        cap = cv2.VideoCapture(job["video"])
        if not cap.isOpened():
            raise JobError("badJob", "cannot open the video")
        fps = cap.get(cv2.CAP_PROP_FPS) or 25.0
        cap.set(cv2.CAP_PROP_POS_MSEC, float(job["from"]) * 1000.0)
        frames = []
        end = float(job["to"]) - float(job["from"])
        while len(frames) / fps < end:
            ok, frame = cap.read()
            if not ok:
                break
            frames.append(frame)
        cap.release()
        if not frames:
            raise JobError("badJob", "no pictures in that stretch")
        progress(inbox, jid, "audio", 0.0)
        prompts = self.audio_prompts(job["audio"], fps, len(frames))
        progress(inbox, jid, "audio", 1.0)

        faces = job.get("faces") or []
        h, w = frames[0].shape[:2]
        boxes = [mouth_box(face_at(faces, i / fps), w, h) for i in range(len(frames))]
        timestep = torch.tensor([0], device=self.torch_device)
        writer = cv2.VideoWriter(job["out"], cv2.VideoWriter_fourcc(*"mp4v"), fps, (w, h))
        batch = 8
        try:
            for start in range(0, len(frames), batch):
                idx = range(start, min(start + batch, len(frames)))
                todo = [i for i in idx if boxes[i] is not None]
                results = {}
                if todo:
                    crops = []
                    for i in todo:
                        x1, y1, x2, y2 = boxes[i]
                        crops.append(cv2.resize(frames[i][y1:y2, x1:x2], (256, 256), interpolation=cv2.INTER_LANCZOS4))
                    lat = torch.cat([self.latents_for_unet(c) for c in crops], dim=0)
                    audio = self.pe(torch.stack([prompts[i] for i in todo]).to(self.torch_device, self.dtype))
                    with torch.no_grad():
                        pred = self.unet(lat, timestep, encoder_hidden_states=audio).sample
                    for i, face in zip(todo, self.decode(pred)):
                        results[i] = face
                for i in idx:
                    frame = frames[i]
                    if i in results:
                        frame = blend(frame, results[i], boxes[i])
                    writer.write(frame)
                progress(inbox, jid, "frames", (idx[-1] + 1) / len(frames))
        except torch.cuda.OutOfMemoryError if hasattr(torch.cuda, "OutOfMemoryError") else MemoryError:
            raise JobError("outOfMemory", "the graphics card ran out of memory")
        finally:
            writer.release()
        progress(inbox, jid, "write", 1.0)

    def photo(self, job, inbox):
        raise JobError("photoNotInPack", "talking photos need the photo model, which this pack does not have yet")


def positional_encoding(d_model, max_len):
    import torch

    class PositionalEncoding(torch.nn.Module):
        def __init__(self):
            super().__init__()
            pe = torch.zeros(max_len, d_model)
            position = torch.arange(0, max_len, dtype=torch.float).unsqueeze(1)
            div = torch.exp(torch.arange(0, d_model, 2).float() * (-math.log(10000.0) / d_model))
            pe[:, 0::2] = torch.sin(position * div)
            pe[:, 1::2] = torch.cos(position * div)
            self.register_buffer("pe", pe.unsqueeze(0))

        def forward(self, x):
            return x + self.pe[:, :x.size(1), :].to(x.device, x.dtype)

    return PositionalEncoding()


def face_at(faces, t):
    """The face nearest in time (Qassa looks twice a second)."""
    best, gap = None, None
    for f in faces:
        rect = f.get("rect")
        if rect is None:
            continue
        d = abs(float(f.get("t", 0.0)) - t)
        if gap is None or d < gap:
            best, gap = rect, d
    return best if gap is not None and gap <= 1.0 else None


def mouth_box(rect, w, h):
    """The square MuseTalk works on: the face's width, ending a little below the chin."""
    if rect is None:
        return None
    left, top, fw, fh = rect
    x1 = int(round(left * w))
    x2 = int(round((left + fw) * w))
    y2 = int(round((top + fh) * h + 10))
    y1 = y2 - (x2 - x1)
    x1, y1 = max(0, x1), max(0, y1)
    x2, y2 = min(w, x2), min(h, y2)
    if x2 - x1 < 32 or y2 - y1 < 32:
        return None
    return x1, y1, x2, y2


def blend(frame, face256, box):
    import cv2
    import numpy as np
    x1, y1, x2, y2 = box
    bw, bh = x2 - x1, y2 - y1
    face = cv2.resize(face256, (bw, bh), interpolation=cv2.INTER_LANCZOS4)
    mask = np.zeros((bh, bw), np.float32)
    cv2.ellipse(mask, (bw // 2, int(bh * 0.72)), (int(bw * 0.36), int(bh * 0.26)), 0, 0, 360, 1.0, -1)
    k = max(3, (bw // 10) | 1)
    mask = cv2.GaussianBlur(mask, (k, k), 0)[..., None]
    out = frame.copy()
    region = out[y1:y2, x1:x2].astype(np.float32)
    out[y1:y2, x1:x2] = (region * (1 - mask) + face.astype(np.float32) * mask).astype(np.uint8)
    return out


# ---- The loop ----


def main(argv):
    models, fake, device = None, False, "auto"
    i = 0
    while i < len(argv):
        if argv[i] == "--models" and i + 1 < len(argv):
            models = argv[i + 1]
            i += 1
        elif argv[i] == "--fake":
            fake = True
        elif argv[i] == "--device" and i + 1 < len(argv):
            device = argv[i + 1]
            i += 1
        i += 1
    try:
        backend = FakeBackend() if fake else MuseTalk(models or ".", device)
    except Exception as e:  # noqa: BLE001 - PyTorch missing or broken
        send("error", id=None, code="noTorch", message=str(e))
        return 2
    send("ready", version=VERSION, device=backend.device, modes=backend.modes)
    inbox = Inbox()
    while True:
        job = inbox.jobs.get()
        kind = job.get("type")
        if kind == "quit":
            return 0
        jid = job.get("id")
        try:
            if kind == "lipSync":
                backend.lip_sync(job, inbox)
            elif kind == "photo":
                backend.photo(job, inbox)
            else:
                send("log", message="unknown message %r" % kind)
                continue
            send("done", id=jid, out=job.get("out"))
        except Cancelled:
            send("error", id=jid, code="cancelled", message="cancelled")
        except JobError as e:
            send("error", id=jid, code=e.code, message=str(e))
        except KeyError as e:
            send("error", id=jid, code="badJob", message="missing %s" % e)
        except Exception as e:  # noqa: BLE001 - every failure reaches Qassa
            sys.stderr.write(traceback.format_exc())
            send("error", id=jid, code="failed", message=str(e))


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
