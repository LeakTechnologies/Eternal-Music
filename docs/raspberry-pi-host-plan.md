# Raspberry Pi headless-host evaluation plan

Status: evaluation plan; no Raspberry Pi hardware baseline has been recorded yet.
This is for the planned headless family-library host, not the Linux desktop
baseline.

## Goal

Choose the lowest-cost Raspberry Pi configuration that is highly usable for a
typical Eternal household without overbuying: a small, reliable host for the
library catalog, sync, streaming and bounded mobile transcoding. Establish
measured bottlenecks and a reference target rather than guessing from CPU
marketing numbers.

## Candidate hardware

| Candidate | CPU / memory | Storage / network | Hypothesis to test |
|---|---|---|---|
| Raspberry Pi Zero 2 W | 4x Cortex-A53 ~1 GHz; fixed 512 MiB | microSD; 2.4 GHz Wi-Fi; USB 2.0 OTG; no Ethernet | Likely minimum-feasibility device for a small library, one or two direct-play clients, no transcoding. Confirm whether startup, scan and memory are acceptable. |
| Raspberry Pi 4B | 4x Cortex-A72 ~1.5 GHz; 1/2/4/8 GiB options | microSD or USB 3 SSD; Gigabit Ethernet | Likely practical sweet spot at 2-4 GiB with SSD. Test whether 8 GiB is needed for larger libraries or concurrent mobile streams. |
| Raspberry Pi 5 | 4x Cortex-A76 ~2.4 GHz; 2/4/8/16 GiB options | microSD or PCIe NVMe; Gigabit Ethernet | Likely comfortable/high-headroom host at 4-8 GiB. Test transcoding and large-library headroom before recommending it. |

These are hypotheses, not claims. Final recommendation is the lowest-cost
configuration that meets the measured workload with headroom.

## Virtual machine and emulation limits

A Windows machine can run ARM64 Linux under QEMU (for example via WSL2) using a
generic `virt` machine or a Raspberry Pi 3/4-class model where supported, with
CPU model, core count and memory chosen to approximate a target. On an x86
Windows host this is software emulation, not hardware virtualization.

Useful VM work:

- ARM64 build and runtime compatibility.
- Memory-floor testing at 512 MiB, 2 GiB, 4 GiB and 8 GiB limits.
- Catalog/database memory growth and gross algorithmic problems.
- Pre-hardware functional smoke tests for the headless host.

Not answered by a VM:

- Real Zero 2 W versus Pi 4/5 responsiveness and throughput.
- microSD versus SSD/NVMe latency and power-loss behavior.
- Wi-Fi versus Ethernet throughput.
- Thermal throttling, power limits, memory bandwidth and GPU behavior.
- Exact Raspberry Pi peripheral behavior; Pi 5 is not a reliable QEMU target.

VM results must be labelled emulated and never recorded as hardware
performance evidence.

## Real-hardware test plan

1. **Workloads**
   - Synthetic or openly licensed test libraries at small, medium and large
     sizes (for example 1k, 10k and 50k tracks with mixed formats).
   - Cold start, initial scan/index, catalog queries, artwork browsing, pairing
     and auth, direct play, mobile-profile transcode, concurrent streams
     (1/2/4 clients), offline download/copy, and library update during playback.

2. **Measurements**
   - Startup time, scan throughput, time-to-first-audio, p95 request latency.
   - CPU per core, peak RSS, swap/OOM, disk I/O, network throughput.
   - Temperature, throttling flags, and whether sustained CPU saturates.
   - Multiple repetitions after warm-up; report median and range.

3. **Efficient hardware coverage**
   - Use one high-RAM board per SoC to approximate lower RAM tiers with kernel
     memory limits or cgroup memory caps; validate the final candidate on the
     exact SKU where possible.
   - Test storage as a separate dimension: microSD versus USB SSD on Pi 4;
     microSD versus NVMe on Pi 5; microSD only on Zero 2 W unless USB storage is
     explicitly tested.
   - Test network as a separate dimension: Wi-Fi versus Ethernet where both are
     available; Zero 2 W is Wi-Fi-only unless USB Ethernet is tested.

4. **Decision criteria**
   - Must not OOM or thrash swap under the normal workload.
   - Must sustain direct playback and normal browsing with CPU headroom.
   - Must remain stable without throttling during the reference workload.
   - Mobile transcode, artwork-heavy browsing, concurrent clients and larger
     libraries are tiered capabilities, not assumptions.
   - Set numeric thresholds after the first real-hardware baseline.

5. **Provisional tiers to validate**
   - **Experimental/minimum:** Zero 2 W 512 MiB for a small library and direct
     streaming only.
   - **Recommended base:** Pi 4 4 GiB with USB SSD, or Pi 5 4 GiB if the price
     difference is small.
   - **Comfortable:** Pi 5 8 GiB with NVMe for larger libraries, concurrent
     clients or mobile transcoding.
   - **Overkill for a typical household:** Pi 5 16 GiB; document supported
     capacity without making it the default recommendation.

## Evidence and privacy

- Use synthetic or openly licensed media, never a personal library.
- Keep raw captures and device identifiers out of the repository; record only
  sanitized hardware class, OS/kernel, storage/network type, library profile
  and measured results.
- Do not record serial numbers, MAC addresses, host addresses or personal paths.
