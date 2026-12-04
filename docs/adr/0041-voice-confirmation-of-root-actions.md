---
title: "ADR 0041: Voice confirmation of root actions: a speaker model that only produces an embedding, a challenge phrase, the password, and no claim against cloned voices"
type: adr
status: accepted
created: 2026-11-30
updated: 2026-12-04
tags: [speech, voice, biometrics, security, root, confirmation, licence, shell]
---

# ADR 0041: Voice confirmation of root actions

## Status

**Accepted (2026-12-04).** Proposed on 2026-11-30; the user accepted every
decision as written: build it as an opt-in (0), CAM++ under CC BY 4.0 (1),
an embedding-only model process and the flow of decision 3 (2, 3), the
password added by S11b-2 (4), the voiceprint at rest for the macOS host
prototype only (5), and voice never required for an account (6). It builds the "Confirming a
root action by voice" section of ADR 0007 and answers its open question ("which
local speaker-verification model to use, its error rates, and its licence").
ADR 0007, 0031 and 0036 stay accepted; ADR 0038 is still proposed and this ADR
assumes it (loopback IP addresses only, the stricter HTTP client). Where this
ADR differs from ADR 0007, it says so: there is one such place (decision 7,
"encrypted"). The evidence is in `docs/s11b-voice-confirmation-research.md`;
this ADR does not repeat it. "Decision N" is a decision of this ADR.

## Context

ADR 0007 lets a root action be confirmed by voice with three things together:
a voiceprint, a random challenge phrase and the person's password, with typed
confirmation always available. S11-2 built the capture, the playback and the
"the system is speaking" gate. What the research found, in short:

- A small local model does the comparison (CAM++, 29 MB, 0.03 s for 3.4 s of
  audio, published EER 0.803 % on VoxCeleb1-O, English), but **no error rate
  exists for Portuguese or for this microphone**, and every attack figure read
  (TTS, voice conversion, cloning from 3 s) says that verification does not
  stop synthetic voices.
- The weights' licence is stated three ways (Apache-2.0, CC BY 4.0, and
  nothing for the YouTube audio they were trained on).
- **The password does not exist on the host.** `--administrator` is a flag
  (ADR 0036), and the typed root confirmation is a `y`/`n` answer.
- ADR 0007 says typed confirmation, with the second factor, is always
  available.

The last point decides what voice is worth, and the ADR says so before it
decides anything.

## What voice adds to the password, and what it does not

Typed confirmation with the password is always available (ADR 0007). So an
attacker who has the password does not need to pass the voice: they type it.
Therefore:

- **Under ADR 0007 as it stands, voice adds no security guarantee.** The voice
  path (voice + challenge + password) is never easier than the typed path
  (password), so it opens no new hole, and it closes none. It is a different
  way to confirm, not a stronger one.
- **The one configuration where voice would add a guarantee** is an account
  where a root action is refused unless the live speaker matches the enrolled
  one **and** the password is right, with no typed path. Against *someone who
  knows the password and is not the person* (a shoulder-surfer, a leaked
  password) that holds up to the model's error rate, if they have no recording
  or clone of the voice. ADR 0007 forbids it (typed confirmation is always
  available, for people who cannot or do not want to speak), and a way out
  that the password alone can take (`--forget-voice`) gives the password-holder
  the same typed path. **This ADR does not propose that configuration**; it
  would be a change to ADR 0007 for the user to make (decision 6).
- **Voice never protects against:** a voice cloned from a few seconds of
  recording, offline or in real time (ASVspoof 2019, ASVspoof 5, VALL-E: the
  attacker knows the phrase before synthesising it, so the challenge does not
  help); another program on the host (it runs as the same user: it can read the
  voiceprint, replace the speaker process, play audio and read the keyboard);
  audio played by anything other than this shell (the `Speaking` gate does not
  see it); the person being forced or tricked into saying yes.
- **The random challenge adds one thing:** a recording made earlier does not
  contain a phrase that did not exist then.

If the user finds that gain too small for its cost, the alternative is
decision 0 below.

## Decision

### 0. Whether to build it

Build it, **as an opt-in** (`--voice-confirm`, with `--listen`), for the
hands-free confirmation ADR 0007 describes, with the claims above and no more:
it gives a person who wants to speak a way to confirm, and no more security. The alternative, **not to build voice confirmation** and
keep typed confirmation with the password for root actions, is sound and
smaller: it removes a model, a process, a biometric file and a licence
question, at the price of no hands-free confirmation. The
user decides (see "Decisions for the user").

### 1. The model and where it runs

- **Model: WeSpeaker CAM++ (VoxCeleb), in ONNX, run by `sherpa-onnx` as a
  separate local process on a loopback IP address**, as Whisper and Piper are
  (ADR 0031, ADR 0038 decision 4). CAM++ is chosen over ResNet34 for being
  three times faster (measured) with a slightly lower published EER; ECAPA
  (PyTorch only) and TitaNet (101 MB, trained also on telephone corpora of
  unread licence) are not chosen.
- **The process returns an embedding and nothing else.** It never returns "same
  speaker", a score or a verdict. The shell holds the voiceprint, computes the
  cosine similarity and applies the threshold in deterministic code. A fake
  speaker process can therefore make a check fail or a wrong embedding appear,
  but it cannot say "yes".
- **A new option `--speaker 127.0.0.1:PORT`**, IP only, through the shared
  HTTP client, with a port (`SpeakerEmbedder`) and a fake for tests next to
  `Transcriber`.
- **The shipped file is pinned by hash.** The sherpa-onnx release copy of
  CAM++ is **not** the file Hugging Face lists (different size and SHA-256).
  S11b-2's first task is to run the official file
  (`voxceleb_CAM++.onnx`, 29 292 449 bytes, LFS SHA-256
  `b50810498b5bcf5773d086f6993d344476bd0c88b566a41e8d801aaf8461efad`)
  and, if it does not load in `sherpa-onnx`, to record the hash of the release
  copy that does and the reason. The measured file must be the shipped file.
- The weights and the `sherpa-onnx` wheel are installed by the user, not
  committed. A release carries the notice of section "Licence" below.
- Memory beside Bonsai, Whisper and Piper is not measured; S11b-2 measures it
  with all four running. The speaker process is started by the user, and only
  needed while a confirmation is possible.

### 2. Enrolment

- Only an administrator enrols (`--enrol-voice`), for their own account, with
  the password and a typed confirmation, **in a session with no model
  involved in the flow** (the questions are fixed text, as in recovery mode).
  Nobody enrols someone else.
- The shell shows five phrases of four words each, drawn at random from the
  closed list of decision 3, one at a time; the person says each. Every
  recording must pass checks in code: length at least 3 s and at most 10 s, not
  clipped, not silent, and its transcript (Whisper) matches the phrase shown
  (decision 3). A recording that fails is repeated, not kept.
- The voiceprint is the normalised mean of the five embeddings, plus the
  identifier of the model (its hash) and a format number. **The audio is never
  written to disk**; it is in memory until the embedding is computed.
- The voiceprint belongs to one user. Verification is **one to one**: the
  session's user, against their own voiceprint. The system never searches
  voiceprints to find who is speaking (ADR 0006's open question about
  recognising a speaker to pick a personality stays open).
- A change of the model (another hash) makes the voiceprint unusable: the shell
  says to enrol again. Re-enrolling replaces the voiceprint and needs the
  password.

### 3. Confirmation by voice (all of it, in this order)

1. The shell shows the root panel, the exact action, as text (ADR 0007, ADR
   0021). **The panel and the challenge are never spoken by the system**; the
   system's own voices cannot say the phrase.
2. It draws a challenge: **four words from a closed list of at least 256 words**
   (about 2^32 combinations), chosen by code, never by a model. It is
   **single-use** (consumed at the first recording, whether it passes or not)
   and **expires after 20 s**. The list is kept in code, in Portuguese and
   English, ordinary words that Whisper writes without ambiguity.
3. The person presses the microphone key and says the phrase. **One recording**
   is made; the same bytes go to the transcriber and to the speaker process.
   (If the two checks used different recordings, an attacker could play a
   recording for the voiceprint and speak the phrase live.)
4. Deterministic checks on that recording, **all of which must pass**:
   - the transcript, normalised (lower case, accents and punctuation removed),
     equals the four words in order;
   - the cosine similarity of the embedding with the voiceprint is **at or above
     the accept threshold**;
   - the cosine similarity with each of the system's own voices (the closed list
     of ADR 0031, as embeddings computed when the voice list is installed) is
     **below the threshold of decision 5**, so audio that is the system's own
     voice is refused even when the gate did not see it;
   - the recording is not older than the challenge and the `Speaking` gate was
     not active at any moment of it.
5. **Only then the password.** The shell asks for it as a typed, hidden prompt
   (decision 6). Asking last means a refused voice never prompts for the
   password, and a password typed on a prompt the person did not expect is
   less likely.
6. Only with the voice checks and the password, `Confirm::root_action` returns
   yes. **At most three voice attempts per action**; then the typed path is
   offered, which is always available.

### 4. What is refused, and how

Refusal is one line naming the **reason code** and nothing else; no score, no
threshold, no hint of what was close.

| Case | Reason code |
|---|---|
| The challenge expired, or was used | `challenge` |
| The transcript is not the phrase | `phrase` |
| Similarity below the accept threshold (another speaker) | `speaker` |
| Similarity with a system voice at or above its threshold | `system_voice` |
| Recording made while the system was speaking | `speaking` |
| The speaker or recogniser process is down, times out, returns a malformed or the wrong-length embedding | `unavailable` |
| No microphone, or the permission is refused | `no_microphone` |
| The password is wrong (the voice may have passed) | `password` |
| No voiceprint enrolled, or enrolled with another model | `not_enrolled` |

A **replayed recording** of the person is refused by `phrase` (it does not
contain the phrase). A **recording of the person saying the phrase**, or a
cloned voice saying it, **passes the voice checks**, and is stopped only by the
password. In every case a failure of the voice path leaves the typed path, with
the password, working (ADR 0007); a failure of speech is never an error of the
request (ADR 0031, section 5, point 6).

### 5. Thresholds, and who decides

- **Code decides, the model never does.** The thresholds, the number of
  attempts, the challenge's lifetime and the reason codes are constants in code
  (`const`), not read from a file the model or a plan can reach, and not
  settings of the personality or the SOUL (ADR 0028 section 5: the voice
  never reaches the resolver, the broker or `Confirm`).
- **Values.** No error rate exists for these models in Portuguese, so no number
  is decided here. S11b-2's first task measures, on audio of real people that
  its author may use and states the conditions of (language, microphone,
  length), the distribution of same-speaker and different-speaker similarities,
  and sets **two constants**: the accept threshold, and the system-voice
  threshold. The rule for choosing them is fixed here: the accept threshold is
  put at the point where the measured false-accept rate is at most 0.1 %, even
  if the false-reject rate is high; **a high false-reject rate costs only a
  typed confirmation, so the operating point favours refusing.** If the
  measured sample cannot show a false-accept rate that low, the report says so
  and the threshold is set at the most conservative value the sample supports.
  Those numbers are written in the S11b-2 report and the ADR is amended with
  them.
- **Not tuned per person.** Five enrolment utterances do not estimate how
  strangers score; a per-person threshold would be a guess.

### 6. The second factor: the password

- ADR 0007 requires the person's own password for any root confirmation, and
  there is none on the host today. This ADR does not weaken that and does not
  invent a password store: **S11b-2 adds a `PasswordVerifier` port**, called
  for every root confirmation, typed or spoken (so the typed path stops being
  a bare `y`).
- **The first adapter checks the account's password on macOS** (from the
  `dscl . -authonly` described in `man dscl`: read, not run; whether it can
  take the password without putting it on a command line is unknown). If S11b-2
  finds no way to check the password without exposing it, it **stops and
  reports**; the options then are a hash kept by the shell (a dependency whose
  licence has to pass ADR 0005) or waiting for S12 (installer, accounts). No
  password is ever put in a command line, a log, a decision-log event, a
  prompt, a plan or a request to any speech process.
- The prompt reads from the terminal with no echo. Three wrong passwords in a
  session lock root confirmation, voice and typed, for the rest of the session
  (a restart of the shell lifts it; the attacker with a keyboard has that
  anyway), and the lock is logged.
- Replacing `--administrator` with real authentication, which ADR 0036 left to
  S11b and S12, is **not done here**: this item verifies the password of the
  person at the keyboard at the moment of a root confirmation. Who may start
  the shell as an administrator stays as ADR 0032 and 0036 left it, until S12.

### 7. The voiceprint at rest (changes ADR 0007 on one point)

ADR 0007 says voiceprints are stored "encrypted". This ADR **supersedes ADR
0007 on that word, **for the host prototype only** (the `intent-shell/` crate
on macOS, where the speech components also run, ADR 0031), as follows. The
Keychain is a macOS facility: the new kernel has nothing equivalent, and this
decision is not the design of voiceprint storage inside the OS (see "Inside the
OS" at the end of this section).

- The file is in the user's own data directory, directory mode 0700, file mode
  0600, owned by the user, written to a temporary name and renamed (as the SOUL
  is). It holds the vector, the model's hash, a format number and the date.
  Nothing else: no audio, no transcript.
- **The vector is encrypted with a key held in the macOS Keychain**, one item
  per user, for this device only. The point is to make a copy of the file (a
  backup, a copied disk) useless alone. It does **not** stop a process of the
  same user, which may use the item. Whether the Keychain's behaviour allows
  this without a prompt for every use was not verified: S11b-2 checks it first.
  If it cannot be done, the file is stored as above with no encryption of its
  own, FileVault is named as the protection of the disk, and the shell says in
  plain words at enrolment that the voiceprint is protected by the file's
  permissions only. That is the case ADR 0007 did not allow, so it needs the
  user's approval to be built that way: S11b-2 does not decide it.
- **Never sent anywhere.** The only process that sees audio is the speaker
  process, on loopback; it keeps nothing.
- **Erasing:** `--forget-voice` (password required) deletes the file and the
  Keychain item. Destroying the key is what erases, since overwriting a file on
  APFS or an SSD does not guarantee the bytes are gone. It does not need the
  voice. Erasing and enrolling again are the way to change a voiceprint.
- GDPR Art. 4(14) and 9 (read) put a voiceprint in the biometric category, with
  explicit consent as a basis; enrolment is that explicit act, and says so.
  The LGPD was not read (unreachable) and is part of the legal review already
  open in the roadmap.

**Inside the OS.** Nothing is decided. A voiceprint there belongs to a system
server that keeps the user's files under the permissions of ADR 0007 and holds
its own key, which depends on the filesystem server, accounts and the installer
(K9, S12), none of which exist yet; and the OS has no audio driver either (S12,
ADR 0031). To keep the choice open, S11b-2 puts the voiceprint behind a
`VoiceprintStore` port (read, write, erase), with the macOS adapter above and a
fake for tests; the checks, the thresholds and the file's contents (the vector,
the model's hash, a format number) do not depend on the adapter. When the OS has
the pieces, a new ADR chooses its adapter and says whether "encrypted" in ADR
0007 is met there.

### 8. What the broker and the log see

- The broker, the resolver, the planner and the model see **nothing of voice**:
  `Confirm::root_action` still returns a `bool` and the plan, the verdicts and
  the `describe()` text are the same as with a typed confirmation (a test
  compares them, as for personalities in ADR 0028 section 5).
- The `Approval` that ADR 0036 requires for a SOUL write can only be built from
  a confirmation that passed this flow or the typed flow with the password.
- **The decision log records** that the confirmation was by `voice` or `typed`,
  who confirmed, the outcome and the reason code on a refusal. It records no
  audio, no transcript, no embedding and no score (a log read later would show
  an attacker how close an attempt was).

### 9. Licence of the model

ADR 0005 says weights carry their own licences, "checked case by case". The
rule ADR 0031 applied to Piper voices (every dataset in the chain CC0, public
domain, CC BY, CC BY-SA, Apache-2.0 or a custom licence that allows use), applied
literally, **fails CAM++ and every other model read**: the chain reaches
VoxCeleb's YouTube audio, to which no licence is stated (VoxCeleb licenses
only the metadata, CC BY-SA 4.0). The argument to accept it anyway: an
embedder produces a vector, not speech, and nothing is distributed as a
voice. The argument against: it is the same unanswered question as Piper's
(is a trained model a derivative of its recordings?), and it has more rows of
unknown rights.

This ADR proposes: **accept CAM++ under the stricter of the stated licences**
(CC BY 4.0, whose attribution the release notice carries), **record the open
question** in the legal review, and ship no weights in this repository. If the
user does not accept, voice confirmation is not built (decision 0).

## Alternatives considered

| Option | For | Against |
|---|---|---|
| **CAM++ in a separate process, embedding only (chosen)** | Small, fast, ONNX, lowest published EER of the small models read; same pattern as Whisper and Piper; the verdict stays in Rust | A third server; English training data; licence question; Python |
| ResNet34 | Close EER, smaller | Three times slower (measured), nothing else gained |
| ECAPA-TDNN (SpeechBrain) | 0.80 % EER, Apache-2.0 card | PyTorch runtime, heavy for a host shell; no ONNX file read |
| TitaNet-Large | 0.66 % EER | 101 MB; also trained on Fisher and Switchboard (terms not read); NeMo |
| In-process (`tract-onnx` or `ort`) | One process, `MIT OR Apache-2.0` | New dependency in a security path; a hand-written filterbank; `tract` not tried; ONNX Runtime licence not verified |
| The process returns a verdict | Less code in the shell | Authentication decided by an untrusted process |
| A spoofing detector (AASIST) as a fourth factor | Helps in the lab (SASV: 23.83 % to 0.13 %) | In-domain results, not shown to hold against an unseen cloner; licence not read; not built |
| Spoken password | Hands-free | Said aloud in front of whoever is there, and recordable |
| Identification (who is speaking) instead of verification | Could pick a personality | A biometric search over all users; far less certain; out of scope |
| **Do not build it** (decision 0) | No model, no biometric file, no licence question; honest about the gain | No hands-free confirmation |

## Consequences

- S11b-2 adds, in `intent-shell/`: the `SpeakerEmbedder` port and a loopback
  adapter, a `PasswordVerifier` port and its first adapter, the voiceprint file,
  `--speaker`, `--voice-confirm`, `--enrol-voice`, `--forget-voice`, the
  challenge, the checks of decision 3 and the logging of decision 8. The
  typed root confirmation gains the password.
- The done condition of S11b (refused for the wrong speaker, for a replayed
  recording, for audio the system is playing and without the second factor;
  passes with all three) is tested with fakes and, for the real audio, with a
  hand test as in S11-2. "Refused for a cloned voice" is **not** a condition,
  and is not claimed.
- The thresholds exist only after S11b-2 measures them; this ADR is amended
  with the numbers.
- A fourth process joins the three of S11-2: more to start, more memory.
- A person who cannot or does not want to speak loses nothing: the typed path
  with the password is unchanged.

## Known limits

- No error rate for Portuguese, a laptop microphone or a 3 s phrase has been
  measured; published rates are English and VoxCeleb.
- No attack was run against the chosen model; the figures are from other
  verifiers.
- Voice does not stop cloned or synthesised voices, nor any process of the
  user's own account. This is stated, not mitigated.
- The `Speaking` gate sees only this shell's playback.
- The password does not exist yet on the host; this ADR depends on S11b-2
  being able to add it, and S12 for the real accounts.
- `--administrator` stays a flag until S12.
- Encryption of the voiceprint on the host is limited to what the Keychain
  allows, and protects copies, not the user's own processes. Inside the OS
  nothing about storing a voiceprint is decided.
- Real microphone capture has never been run (S11-2), so no recording-quality
  assumption is checked.

## Decisions for the user

0. Build voice confirmation as an opt-in with the limited claim above, or do
   not build it (keep typed confirmation with the password)?
1. Accept CAM++ with the licence reading of decision 9, and the open question
   in the legal review.
2. Accept a model process that returns only an embedding, with the comparison
   and thresholds in Rust (decisions 1 and 5), and the rule that the accept
   threshold favours refusing.
3. Accept the flow of decision 3: one recording for both checks, a single-use
   four-word challenge from a closed list, the system-voice check, voice before
   password, three attempts.
4. Accept that S11b-2 adds the password to the typed confirmation too
   (decision 6), and that it stops and reports if the password cannot be
   checked safely.
5. Accept the supersession of "encrypted" in ADR 0007 **for the macOS host
   prototype only** (decision 7): Keychain-encrypted if workable, and your
   approval if only a 0600 file is possible; storage inside the OS is left to a
   later ADR, behind a `VoiceprintStore` port.
6. Decide whether voice may ever be **required** for an account (no typed
   path). It is the only configuration where voice adds a guarantee, and it
   would change ADR 0007's rule that typed confirmation is always available.
   This ADR recommends **no**: the accessibility rule is worth more than the
   gain, which the research puts as small (no protection against cloning, none
   against the user's own processes).
