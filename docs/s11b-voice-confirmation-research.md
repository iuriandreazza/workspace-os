---
title: "S11b-1 research: confirming root actions by voice, local speaker verification, attacks and the storage of a voiceprint"
type: research
status: done
created: 2026-11-30
updated: 2026-11-30
tags: [research, speech, speaker-verification, voice, biometrics, security, licence, s11b]
---

# S11b-1 research: confirming root actions by voice, local speaker verification, attacks and the storage of a voiceprint

Roadmap item S11b-1. Input to ADR 0041, which settles what this document only
lays out. It does not reopen ADR 0002 (the model proposes, deterministic code
decides), ADR 0007 (root actions need a confirmation; by voice, three things
together), ADR 0031 (local speech, separate loopback processes) or ADR 0036
(`--administrator` is a flag, not authentication). It builds on
`docs/s11-speech-research.md` and `docs/s11-2-speech.md` and does not repeat
them.

## Method and limits

The labels are those of `docs/s11-speech-research.md`:

- **source**: read in this session, with the link.
- **measured**: run on this machine, with the command in "Commands".
- **vendor**: a figure or claim from the project that makes the thing; not
  checked here.
- **unverified**: recalled, or not reachable. Do not build a decision on it.

How the sources were read: READMEs, model cards, licence files and the Hugging
Face `api/models` metadata were fetched with `curl` into a scratch directory
and read there; papers were read as the arXiv abstract and, for the numbers
quoted, the PDF text (`pdftotext`). Search results were used to find sources,
never as a source. A licence a card declares is a reading of the project, not
legal advice (as in ADR 0017). The microphone was never opened. Nothing was
added to the repository, and nothing downloaded was run except two small
`.onnx` files, in a throw-away Python virtual environment (`uv venv`) in the
session scratch directory. No weights were downloaded whose licence does not
allow use (all of them allow it as written; see section 1 for how uncertain the
written licences are).

Machine: Apple M1, 8 GB, macOS 27.2.

Pinned heads at the time of reading:

| Source | Pin |
|---|---|
| `wenet-e2e/wespeaker` (`master`) | `9fecd6cb4f47475d01761d87c826298dff4ef18c` |
| `speechbrain/speechbrain` (`develop`) | `c672b6607d195b1fd2bf6e66c4b1eb281798bc02` |
| `modelscope/3D-Speaker` (`main`) | `065629c313eaf1a01c65c640c46d77e61e9607b4` |
| `k2-fsa/sherpa-onnx` (`master`) | `f5c335b4f9e6ea8a2271e593b02e715d32a02244` |
| HF `Wespeaker/wespeaker-voxceleb-campplus` | `acf623ad8ca746e50baa432255cf8fc57c669c45` |
| HF `Wespeaker/wespeaker-voxceleb-resnet34` | `ff1ac5bca8ef11e90662b879aa923979e0bd277b` |
| HF `speechbrain/spkrec-ecapa-voxceleb` | `0f99f2d0ebe89ac095bcc5903c4dd8f72b367286` |
| HF `nvidia/speakerverification_en_titanet_large` | `0dc382f40121a5fbd34db10a2bb04d826c2be6a8` |

## 1. Which models, and under which licence

Speaker **verification** (is this the enrolled person?) is a one-to-one
comparison of two fixed-length vectors (embeddings) from a neural network,
usually by cosine similarity, against a threshold. All candidates below work
that way.

| Model | Size | Params | Published EER (VoxCeleb1-O cleaned, English) | Code licence | Weights licence as declared | Runtime |
|---|---|---|---|---|---|---|
| WeSpeaker CAM++ (VoxCeleb) | 29.3 MB onnx | 7.18 M | 0.803 % (no large-margin fine-tuning, no score normalisation); 0.659 % with both | Apache-2.0 | HF card: `apache-2.0`; WeSpeaker docs: "follows CC BY 4.0, as VoxCeleb" | ONNX |
| WeSpeaker ResNet34 (VoxCeleb) | 26.5 MB onnx | 6.63 M | 0.867 % (same conditions) | Apache-2.0 | same two statements | ONNX |
| WeSpeaker ECAPA-TDNN512 | not read | 6.19 M | 1.069 % | Apache-2.0 | same two statements | ONNX |
| SpeechBrain ECAPA-TDNN | `embedding_model.ckpt` in a PyTorch repo (size not read) | not read | 0.80 % ("Voxceleb1-test set (Cleaned)", 2021-03-05 release) | Apache-2.0 | HF card: `apache-2.0` | PyTorch / SpeechBrain |
| NVIDIA TitaNet-Large | 101 MB (sherpa-onnx copy) | 23 M | 0.66 % | NeMo, not read | HF card: `cc-by-4.0`; trained on VoxCeleb **and Fisher and Switchboard** | NeMo, or ONNX copy |
| 3D-Speaker CAM++ / ERes2Net | 26 to 220 MB onnx (sherpa-onnx copies) | not read | not read | Apache-2.0 (repository README) | not read | ONNX |
| `microsoft/wavlm-base-plus-sv` | `pytorch_model.bin` (size not read) | not read | not read | not read | HF card declares no licence field | PyTorch |
| `pyannote/wespeaker-voxceleb-resnet34-LM` | `pytorch_model.bin` | not read | not read | not read | HF card: `cc-by-4.0` | PyTorch |

Sources: the WeSpeaker README and `docs/pretrained.md`; the recipe table
`examples/voxceleb/v2/README.md` (columns `vox1-O-clean`, `vox1-E-clean`,
`vox1-H-clean`; the parameter counts and the EER are from there, **vendor**);
the SpeechBrain and TitaNet model cards; the HF `api/models` metadata of each
repository; the sherpa-onnx release `speaker-recongition-models` (asset sizes).
Links in "Sources".

What the table says, and what it does not:

1. **The published error rates are English, VoxCeleb, celebrity interview
   audio from YouTube, and long enough utterances** (the VoxCeleb recipes score
   utterances of several seconds; `Wespeaker/pretrained.md` says the LM variants
   do better on audio "> 3 s"). They are not Portuguese, not a person at a
   laptop microphone, not a 3 s challenge phrase. No source read gives an EER
   for Brazilian Portuguese. **Not measured, not found.**
2. **Language mismatch is a known weakness.** The TidyVoice 2026 challenge plan
   opens with "the performance of speaker verification systems degrades
   significantly under language mismatch ... exacerbated by the field's reliance
   on English-centric data" (arXiv 2601.21960), and a bilingual same-speaker
   study of five Iberian languages finds language mismatch "remains the main
   driver of cross-lingual performance loss" (arXiv 2607.01161, for a HuBERT
   system, not these models). For this item the enrolment and the check are in
   the same language, so the mismatch is the training data's (English) against
   the person's (Portuguese), not enrolment against check. How much that costs
   was **not measured**.
3. **The weights' licence is stated three ways, and none is the whole story.**
   - The Hugging Face cards of the WeSpeaker VoxCeleb models and of the
     SpeechBrain ECAPA say `apache-2.0`.
   - `wenet-e2e/wespeaker/docs/pretrained.md` says: "The pretrained model in
     WeNet follows the license of it's corresponding dataset. For example, the
     pretrained model on VoxCeleb follows Creative Commons Attribution 4.0
     International License, since it is used as license of the VoxCeleb dataset."
   - The VoxCeleb pages (`vox1.html`, `vox2.html`) license only the **metadata**,
     "Creative Commons Attribution-ShareAlike 4.0", and say the audio comes from
     YouTube videos ("We provide URLs for each YouTube video and timestamps for
     utterances"). The page states no licence for the audio. **Not read:** any
     statement of who holds the rights to that audio.
   - TitaNet is also trained on Fisher and Switchboard, which are, as far as the
     card says, telephone corpora; their licence terms were **not read**.

   ADR 0031 refused Piper voices whose training chain reached non-commercial or
   unlicensed recordings, and checked "the file, not the name". The same test,
   applied literally, would fail every model above, because the chain reaches
   YouTube audio with no stated licence. The difference to argue is that a
   speaker embedder does not synthesise or reproduce anyone's voice and is not
   a voice that is distributed to be used; the question Piper itself "declines
   to answer" (whether a trained model is a derivative of its recordings,
   `docs/s11-speech-research.md`) is the same one. That is a decision for the
   user, in ADR 0041, not something this research can settle.
4. **The file is not the one the vendor lists.** The files fetched for the
   measurement are the sherpa-onnx release copies (`wespeaker_en_voxceleb_CAM++.onnx`,
   29 281 636 bytes, SHA-256 `7acd352a...e5fc`; `wespeaker_en_voxceleb_resnet34.onnx`,
   26 534 365 bytes, `5ef208a9...fe94`). The official files on Hugging Face
   (`voxceleb_CAM++.onnx`, 29 292 449 bytes, LFS SHA-256 `b5081049...efad`;
   `voxceleb_resnet34.onnx`, 26 534 127 bytes, `9fea6516...56a1`) **have different
   sizes and different hashes**: the sherpa-onnx copies are re-exports (sherpa-onnx
   reads metadata from the model file; that this is the reason was **not
   verified**). The release page states no licence of its own. A shipped file
   must be pinned by hash, as ADR 0031 does for voices, and the one that is
   measured must be the one that is shipped.
5. **The licence of the runtimes.** `sherpa-onnx`: Apache-2.0 (LICENSE read).
   `3D-Speaker`: Apache-2.0 (README). `tract-onnx` (pure Rust ONNX runtime) and `ort`
   (Rust binding of ONNX Runtime): `MIT OR Apache-2.0` (crates.io API), so usable
   under their MIT terms under ADR 0005; whether `tract` runs these graphs was
   **not tried**. The licence of ONNX Runtime itself: **unverified** (the raw
   LICENSE URL returned 404). AASIST (a spoofing detector, section 3): licence
   **not read**.

## 2. Running it: processes, memory and speed

**Measured** (`tools/embed.py`, `sherpa-onnx` 2.0.3 in a throw-away venv, two
threads, CPU, 12 WAV files of 3.4 s on average made with macOS `say`):

| | CAM++ | ResNet34 |
|---|---|---|
| Embedding dimension | 512 | 256 |
| Model load | 0.45 s | 0.04 s (file already cached) |
| Embedding of 3.4 s of audio | 0.032 s mean, 0.037 s max | 0.102 s mean, 0.109 s max |
| Peak RSS of the whole Python process (`ru_maxrss`) | 145 MB | 122 MB |

Both are far below the budget of a confirmation. The RSS includes the Python
interpreter and `numpy`, so the model itself is smaller. It was **not
measured next to** Bonsai, Whisper and Piper; those three leave 15 % free
memory on this machine (`docs/s11-2-speech.md`), so a fourth process of about
150 MB is plausible but unproven there. Since a speaker process is only needed
when a root action is being confirmed, it can be started on demand.

How it could run:

| Way | Licence | For | Against |
|---|---|---|---|
| A separate process on loopback, like Whisper and Piper (sherpa-onnx, Python) | Apache-2.0 stays outside the GPL-2.0 binary | Same pattern as ADR 0031 and ADR 0038 (loopback IP only, shared HTTP client); replaceable; no new Rust dependency | A third small server to start; Python, as Piper |
| In the shell with `tract-onnx` or `ort` | `MIT OR Apache-2.0` | One process | A new dependency in a security path; a hand-written log-mel filterbank in Rust (the WeSpeaker models take 80-dimensional filterbank features; the code that computes them was not read); whether `tract` runs the graphs not tried; `ort` needs ONNX Runtime binaries |
| A new Rust crate over sherpa-onnx | Apache-2.0 only | Convenient | Refused for linking by ADR 0005 |

## 3. What is known about attacks, and what each defence covers

The attacks ADR 0007 names, with what the sources say.

**Synthetic and converted speech (TTS, voice conversion).**
- ASVspoof 2019 (arXiv 1911.01601): "ASV systems are vulnerable to replay,
  speech synthesis, and voice conversion attacks". On the development set the
  waveform-concatenation TTS attack A04 "increased the EER from 2.43% to
  63.02%"; on the evaluation set the same attack (A16) reached 64.52 %. The
  paper also reports "spoofed data that cannot be differentiated from bona-fide
  utterances even by human subjects".
- ASVspoof 5 (arXiv 2502.08857; crowdsourced, about 2 000 speakers, 32 attack
  algorithms, ECAPA-TDNN as the verifier): with spoofed trials in the mix the
  verifier's EER is "almost universally higher"; "of the 16 [evaluation]
  attacks, 14 lead to EERs higher than 20%"; the worst development attack gives
  37.10 %; and "the most effective attack algorithms are not necessarily those
  implemented with the latest technology" (legacy unit-selection TTS did best).
- Zero-shot cloning needs only a few seconds of the target: VALL-E (arXiv
  2301.02111) synthesises "personalized speech with only a 3-second enrolled
  recording of an unseen speaker as an acoustic prompt". Any recording of the
  person (a call, a video) is that prompt. **Not read:** a measurement of such a
  system against the models of section 1.
- The numbers above are for the ASVspoof verifier, **not for CAM++ or
  ResNet34**, and for English. They show the class of attack, not how a
  particular model here would fare. **Not measured**: any of these attacks
  against these models.

**Replayed recording.** ASVspoof 2019 includes replay in its physical-access
scenario, and ReMASC (arXiv 1904.03365) is a corpus of genuine and replayed
commands for voice-controlled devices; both exist because replay works against
verification. A replay of a **fixed** recording cannot contain a phrase that
did not exist when it was recorded. That is what a random challenge buys, and
all that it buys.

**A spoofing countermeasure helps in the lab.** The SASV 2022 challenge (arXiv
2203.14732) reports the top system reducing "the equal error rate of a
conventional speaker verification system from 23.83% to 0.13%" once spoofing
detection is integrated, and a single-speaker study of cloned-voice detection
reports "an equal error rate between 0% and 4%" (arXiv 2307.07683, "trained
on a single speaker's voice"). Both are trained on the attacks of the
challenge or on the cloner used; neither says it holds against a cloner it has
not seen. **Not tried** here; AASIST's licence **not read**.

**What the system itself plays.** ADR 0007: "this system has a loudspeaker and
its own speech synthesis, so audio it plays could try to confirm an action".
What exists (S11-2): `Speaking`, a counter that is above zero from the moment a
reply is queued until it has been played; `Ear::start` refuses to record while
it is above zero (`intent-shell/src/speech.rs`). What it covers: audio **this
shell** plays. What it does not cover: audio from any other program on the
machine (a browser, a video call, another terminal), and a person or device in
the room. Not verifiable from here: whether a loopback of the macOS output
reaches the microphone.

**Measured, as a sanity check only** (macOS `say`, four pt-BR voices, three
sentences each, CAM++ and ResNet34 of section 2). Same voice, different
sentence: cosine 0.706 to 0.968 (CAM++), 0.922 to 0.969 (ResNet34). Different
voice: up to 0.727 for three of the pairs, **0.988 (CAM++) and 0.992 (ResNet34)
between two voices that appear to come from one synthesiser** (the pt-BR "Eddy" and "Reed" of macOS; their WAV files
have almost the same length, 118 932 and 118 936 bytes, which suggests one
engine, not verified). So two synthetic voices of one engine are, to these
models, nearly the same speaker: a system voice is indistinguishable from
another one made by the same engine, and a cloner that reproduces the timbre
reproduces the score. This gives **no threshold and no error rate**: the data
are twelve utterances of synthetic voices, not people.

What each defence covers, as far as the sources go:

| Attack | Random challenge | Voiceprint | `Speaking` gate | Password (typed) | Replay detection (not built) |
|---|---|---|---|---|---|
| A recording of the person made earlier | Yes, if the phrase is single-use and the recording cannot contain it | No (it sounds like the person) | n/a | n/a | Possible |
| Another person | No | Yes, up to the model's error | n/a | n/a | n/a |
| TTS or voice conversion of the person, offline | No: the attacker has the phrase before synthesising | No (see ASVspoof) | n/a | n/a | In the lab, per attack |
| TTS or voice conversion of the person, in real time | No | No | n/a | n/a | Not shown |
| Audio the shell is playing | Yes in part (the system would have to speak the phrase, and the phrase is never spoken by it) | Possibly (a system voice is a known voice) | Yes, while it plays | n/a | n/a |
| Audio from another program or a person in the room | No | No | **No** | n/a | n/a |
| Someone who knows the password and is not the person | The voice and the challenge | Yes | n/a | **No (that is the attack)** | n/a |
| A process of the same user on the same host | **No**: it can read the voiceprint, replace the speaker server, play audio, read the keyboard | No | No | No | No |
| Anyone with the password, using the typed path | not involved | not involved | n/a | **No** | n/a |

The last row decides what voice is worth: see ADR 0041.

## 4. Where and how to keep a voiceprint

A voiceprint is what a verification model computes from a person's voice. It
is biometric data in the sense of the GDPR: "personal data resulting from
specific technical processing relating to the physical, physiological or
behavioural characteristics of a natural person, which allow or confirm the
unique identification of that natural person" (Art. 4(14), read at
gdpr-info.eu), and its processing "for the purpose of uniquely identifying a
natural person" is in the special categories that Art. 9(1) prohibits unless a
condition in Art. 9(2) applies, one of which is explicit consent (read). The
Brazilian LGPD: **unverified** (planalto.gov.br did not answer; not quoted from
memory). The system is local and the data never leaves the machine (ADR 0007),
which is the main mitigation, but the treatment is the same: collect with an
explicit act, keep little, let the person erase it.

What is stored is the embedding (a vector of 256 or 512 floating-point
numbers, or the mean of several), not the audio. Whether an embedding can be
inverted into speech: **not found, unverified**; the design treats it as
sensitive regardless.

Facts needed to keep one, from the repository:

- ADR 0007: "Voiceprints are biometric data: they are stored only on the
  machine, encrypted, and are never sent anywhere."
- The SOUL and the history use files with an owner and a directory only the
  user can open (`docs/s10-soul-evolution.md`); the playback directory is
  private to the user (`audio.rs`, `private_directory`).
- The shell runs as the logged-in user and `--administrator` is a flag (ADR
  0036): there is no authentication, and so no password to check, on the host
  today (`rg -i password intent-shell/src` finds nothing). The typed root
  confirmation is a `[y]`/`[n]` answer (`plain.rs`, `tui/mod.rs`).

What "encrypted" can mean on this host, none of it tried:

| Mechanism | What it protects | What it does not |
|---|---|---|
| Owner-only file (0600) in a directory 0700 | Other local users | Backups, a copy of the disk, a process of the same user |
| The above, with the vector encrypted by a key in the macOS Keychain | A copy of the file elsewhere | A process of the same user that may use the Keychain item (the prompt behaviour was **not verified**) |
| The above, with the key derived from the person's password | The same | Adds a password-hashing dependency (licence **not read**) and a way to lose the voiceprint when the password changes |
| FileVault (disk encryption) | A stolen powered-off machine | Everything after login |

Erasing: deleting the file; on APFS with snapshots and SSD wear levelling an
overwrite does not guarantee the bytes are gone (general knowledge,
**unverified** here), which is the argument for **encrypting with a key that is
destroyed** to erase.

## 5. What could not be verified

1. Any error rate for Brazilian Portuguese, for a laptop microphone, or for
   3 s of speech, for any model here.
2. How much the English-centric training costs a Portuguese speaker.
3. Any attack against these models; every attack figure is for another
   verifier.
4. The rights to the VoxCeleb audio; the Fisher and Switchboard terms.
5. Whether the official Hugging Face `.onnx` files run in sherpa-onnx, and why
   the release copies differ.
6. Memory with all four servers running at once.
7. LGPD (unreachable), the ONNX Runtime licence (404), the AASIST licence,
   `tract` on these graphs, and embedding inversion.
8. How a macOS user's password could be checked from the shell: `man dscl`
   describes `authonly [user [password]]` ("used to verify the password of a
   named user"), which was **read, not run**; how to pass the password without
   putting it on a command line, or whether a sandboxed or non-interactive use
   works, is unknown.
9. The macOS Keychain behaviour of section 4.
10. Real microphone capture (as in S11-2, nobody ran it).

## 6. Recommendation of the research

1. A verification model is usable on this machine: CAM++ is small (29 MB),
   fast (0.03 s per 3.4 s of audio, measured) and has the lowest published EER
   of the small ONNX models read (0.803 % on VoxCeleb1-O-clean, English). ResNet34 is
   close and slower; TitaNet is larger and its training data includes
   telephone corpora of unread licence.
2. No source supports a claim of protection against synthetic or cloned voices.
   Every one that was read says the contrary for the class of attack.
3. The licence position of the weights is a decision, not a fact.
4. The password the design depends on does not exist on the host yet.

## 7. Commands

```bash
# the throw-away environment (scratch directory, not in the repository)
uv venv -q --python 3.12 venv
uv pip install -q --python venv/bin/python sherpa-onnx numpy      # sherpa-onnx 2.0.3, numpy 2.5.5

# the two files measured (sherpa-onnx release "speaker-recongition-models")
curl -sL -o wespeaker_en_voxceleb_CAM++.onnx \
  https://github.com/k2-fsa/sherpa-onnx/releases/download/speaker-recongition-models/wespeaker_en_voxceleb_CAM++.onnx
curl -sL -o wespeaker_en_voxceleb_resnet34.onnx \
  https://github.com/k2-fsa/sherpa-onnx/releases/download/speaker-recongition-models/wespeaker_en_voxceleb_resnet34.onnx
shasum -a 256 *.onnx

# the hashes of the official files (the LFS sha256 field)
curl -sL "https://huggingface.co/api/models/Wespeaker/wespeaker-voxceleb-campplus?blobs=true"
curl -sL "https://huggingface.co/api/models/Wespeaker/wespeaker-voxceleb-resnet34?blobs=true"

# the test audio: three pt-BR sentences in each of four macOS voices (Luciana and
# the pt-BR Eddy, Flo and Reed), 16 kHz mono 16-bit
say -v "<voice>" -o x.aiff "<sentence>" && afconvert -f WAVE -d LEI16@16000 -c 1 x.aiff x.wav

# the measurement: embeddings with SpeakerEmbeddingExtractor(num_threads=2, provider="cpu"),
# cosine between all pairs, time per embedding, resource.getrusage(RUSAGE_SELF).ru_maxrss
venv/bin/python -I tools/embed.py models/wespeaker_en_voxceleb_CAM++.onnx audio
venv/bin/python -I tools/embed.py models/wespeaker_en_voxceleb_resnet34.onnx audio

# the password check that exists on macOS (read, not run)
man dscl | col -b | rg -n -A4 authonly
```

The scripts `gen.sh` and `embed.py` are small (a loop over the voices; an
extractor, cosine similarities and a timer); they are not committed because
the numbers they give are a sanity check, not a result that S11b-2 relies on.

## Sources

Read, in this session:

- WeSpeaker: https://github.com/wenet-e2e/wespeaker (README, `LICENSE`),
  https://github.com/wenet-e2e/wespeaker/blob/master/docs/pretrained.md,
  https://github.com/wenet-e2e/wespeaker/blob/master/examples/voxceleb/v2/README.md
- HF metadata and cards: https://huggingface.co/Wespeaker/wespeaker-voxceleb-campplus,
  https://huggingface.co/Wespeaker/wespeaker-voxceleb-resnet34,
  https://huggingface.co/Wespeaker/wespeaker-voxceleb-ecapa-tdnn512,
  https://huggingface.co/speechbrain/spkrec-ecapa-voxceleb,
  https://huggingface.co/nvidia/speakerverification_en_titanet_large,
  https://huggingface.co/microsoft/wavlm-base-plus-sv,
  https://huggingface.co/pyannote/wespeaker-voxceleb-resnet34-LM
- 3D-Speaker: https://github.com/modelscope/3D-Speaker (README, licence)
- sherpa-onnx: https://github.com/k2-fsa/sherpa-onnx (LICENSE),
  https://github.com/k2-fsa/sherpa-onnx/releases/tag/speaker-recongition-models,
  https://k2-fsa.github.io/sherpa/onnx/speaker-identification/index.html
- VoxCeleb: https://www.robots.ox.ac.uk/~vgg/data/voxceleb/ (and `vox1.html`, `vox2.html`)
- ECAPA-TDNN: https://arxiv.org/abs/2005.07143
- ASVspoof 2019: https://arxiv.org/abs/1911.01601 ; ASVspoof 5: https://arxiv.org/abs/2502.08857
- SASV 2022: https://arxiv.org/abs/2203.14732 ; ReMASC: https://arxiv.org/abs/1904.03365
- Cloned-voice detection: https://arxiv.org/abs/2307.07683 ; VALL-E: https://arxiv.org/abs/2301.02111
- Language mismatch: https://arxiv.org/abs/2601.21960, https://arxiv.org/abs/2607.01161
- GDPR Art. 4 and Art. 9: https://gdpr-info.eu/art-4-gdpr/, https://gdpr-info.eu/art-9-gdpr/
- crates.io API for `ort` and `tract-onnx`; https://github.com/sonos/tract (README)
- `man dscl` on this machine
