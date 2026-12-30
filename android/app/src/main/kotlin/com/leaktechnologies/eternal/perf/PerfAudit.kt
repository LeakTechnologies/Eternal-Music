package com.leaktechnologies.eternal.perf

import android.app.Activity
import android.content.Context
import android.content.Intent
import android.os.Build
import android.os.Debug
import android.os.Handler
import android.os.Looper
import android.os.PowerManager
import android.util.Log
import android.view.FrameMetrics
import android.view.Window
import com.leaktechnologies.eternal.BuildConfig
import java.io.File
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale
import kotlin.math.roundToInt

/**
 * Debug-only frame audit. It records the same window frames the UI thread
 * produces, without drawing anything or changing behaviour.
 *
 * Start a scenario by launching the activity with `--es perf_tag <name>`.
 * Stop it by launching again with `--ez perf_stop true` and the same activity
 * single-top. The summary is logged under `EternalPerfAudit` and a CSV plus
 * summary are written to the app's external files directory.
 */
object PerfAudit {
  private const val TAG = "EternalPerfAudit"
  private const val FRAME_BUDGET_60 = 16_666_667L
  private const val FRAME_BUDGET_30 = 33_333_333L

  data class PhaseWindow(val name: String, val startMark: String, val endMark: String)
  data class StopResult(val summary: String, val phases: Map<String, String>)

  private var window: Window? = null
  private var listener: Window.OnFrameMetricsAvailableListener? = null
  private var tag: String = ""
  private var startedAt: Long = 0L
  private val totals = ArrayList<Long>(4096)
  private val inputs = ArrayList<Long>(4096)
  private val layouts = ArrayList<Long>(4096)
  private val draws = ArrayList<Long>(4096)
  private val syncs = ArrayList<Long>(4096)
  private val issues = ArrayList<Long>(4096)
  private val swaps = ArrayList<Long>(4096)
  private val frameTimes = ArrayList<Long>(4096)
  private val rows = ArrayList<String>(4096)
  private val marks = ArrayList<String>(32)
  private val markEntries = ArrayList<Pair<Long, String>>(32)
  private val ticks = ArrayList<Long>(256)
  private const val TICK_WINDOW_MS = 90L

  fun onIntent(activity: Activity, intent: Intent?) {
    if (!BuildConfig.DEBUG || intent == null) return
    if (intent.getBooleanExtra("perf_stop", false)) {
      stop(activity)
      return
    }
    val requested = intent.getStringExtra("perf_tag")?.trim().orEmpty()
    if (requested.isNotEmpty()) start(activity, requested)
  }

  fun start(activity: Activity, name: String) {
    if (!BuildConfig.DEBUG) return
    stop(activity, log = false)
    tag = name
    startedAt = System.currentTimeMillis()
    totals.clear(); inputs.clear(); layouts.clear(); draws.clear()
    syncs.clear(); issues.clear(); swaps.clear(); frameTimes.clear(); rows.clear()
    marks.clear(); markEntries.clear(); ticks.clear()
    val target = activity.window ?: return
    val handler = Handler(Looper.getMainLooper())
    val callback = Window.OnFrameMetricsAvailableListener { _, metrics, _ ->
      val total = metrics.getMetric(FrameMetrics.TOTAL_DURATION)
      val input = metrics.getMetric(FrameMetrics.INPUT_HANDLING_DURATION)
      val layout = metrics.getMetric(FrameMetrics.LAYOUT_MEASURE_DURATION)
      val draw = metrics.getMetric(FrameMetrics.DRAW_DURATION)
      val sync = metrics.getMetric(FrameMetrics.SYNC_DURATION)
      val issue = metrics.getMetric(FrameMetrics.COMMAND_ISSUE_DURATION)
      val swap = metrics.getMetric(FrameMetrics.SWAP_BUFFERS_DURATION)
      totals.add(total); inputs.add(input); layouts.add(layout); draws.add(draw)
      syncs.add(sync); issues.add(issue); swaps.add(swap)
      frameTimes.add((System.currentTimeMillis() - startedAt).coerceAtLeast(0))
      rows.add("$total,$input,$layout,$draw,$sync,$issue,$swap")
    }
    window = target
    listener = callback
    target.addOnFrameMetricsAvailableListener(callback, handler)
    Log.i(TAG, "start scenario=$tag")
  }

  /**
   * Add a timestamped marker to the current scenario. This is how a load-time
   * assessment joins frame data to the visible milestone that was late.
   */
  fun mark(event: String) {
    if (tag.isBlank()) return
    val elapsed = (System.currentTimeMillis() - startedAt).coerceAtLeast(0)
    marks.add("${elapsed}ms:$event")
    markEntries.add(elapsed to event)
  }

  /**
   * Record when a periodic UI update (for example a 500 ms playback position
   * tick) reached the UI thread. Phase summaries compare the arriving frame
   * with these timestamps to tell whether the slow tail is tick-driven.
   */
  fun tick() {
    if (tag.isBlank()) return
    ticks.add((System.currentTimeMillis() - startedAt).coerceAtLeast(0))
  }

  fun stop(activity: Activity, log: Boolean = true): String? =
    stopWithPhases(activity, emptyList(), log)?.summary

  /**
   * Stop the audit and also summarize frames inside explicit mark windows
   * (for example prepare, seek and steady playback).
   */
  fun stopWithPhases(
    activity: Activity,
    phases: List<PhaseWindow>,
    log: Boolean = true,
  ): StopResult? {
    val target = window ?: return null
    listener?.let { target.removeOnFrameMetricsAvailableListener(it) }
    window = null
    listener = null
    if (!log || tag.isBlank()) return null
    val elapsed = (System.currentTimeMillis() - startedAt).coerceAtLeast(1)
    val frames = totals.size
    if (frames == 0) {
      val summary = "scenario=$tag frames=0 elapsedMs=$elapsed"
      Log.i(TAG, summary)
      write(activity, summary, emptyMap())
      tag = ""
      return StopResult(summary, emptyMap())
    }
    val p50 = percentile(totals, 0.50)
    val p90 = percentile(totals, 0.90)
    val p95 = percentile(totals, 0.95)
    val p99 = percentile(totals, 0.99)
    val over16 = totals.count { it > FRAME_BUDGET_60 }
    val over33 = totals.count { it > FRAME_BUDGET_30 }
    val fps = frames * 1000.0 / elapsed
    val thermal = thermalStatus(activity)
    val pss = memoryPssKb()
    val summary = buildString {
      append("scenario=$tag frames=$frames elapsedMs=$elapsed fps=${fps.roundToInt()} ")
      append("p50=${ms(p50)} p90=${ms(p90)} p95=${ms(p95)} p99=${ms(p99)} ")
      append("over16=$over16 over33=$over33 ")
      append("inputP50=${ms(percentile(inputs, 0.50))} drawP50=${ms(percentile(draws, 0.50))} ")
      append("syncP50=${ms(percentile(syncs, 0.50))} swapP50=${ms(percentile(swaps, 0.50))} ")
      append("thermal=$thermal pssKb=$pss")
      if (marks.isNotEmpty()) append(" marks=${marks.joinToString("|")}")
    }
    val phaseSummaries = linkedMapOf<String, String>()
    for (phase in phases) {
      phaseSummary(phase)?.let { phaseSummaries[phase.name] = it }
    }
    Log.i(TAG, summary)
    phaseSummaries.values.forEach { Log.i(TAG, it) }
    write(activity, summary, phaseSummaries)
    tag = ""
    return StopResult(summary, phaseSummaries)
  }

  private fun phaseSummary(phase: PhaseWindow): String? {
    val start = markEntries.firstOrNull { it.second == phase.startMark }?.first ?: return null
    val end = markEntries.firstOrNull { it.first >= start && it.second == phase.endMark }?.first
      ?: return null
    val indices = frameTimes.indices.filter { frameTimes[it] >= start && frameTimes[it] < end }
    if (indices.isEmpty()) {
      return "phase=${phase.name} frames=0 elapsedMs=${(end - start).coerceAtLeast(1)}"
    }
    val total = indices.map { totals[it] }
    val draw = indices.map { draws[it] }
    val swap = indices.map { swaps[it] }
    val elapsed = (end - start).coerceAtLeast(1)
    val inPhaseTicks = ticks.filter { it >= start && it < end }
    // FrameMetrics delivers a frame's metrics shortly after the frame that
    // handled the tick; a frame belongs to a tick if a tick landed in the
    // [frame - TICK_WINDOW, frame + 5 ms] window.
    val tickFrames = indices.filter { i ->
      val frameTime = frameTimes[i]
      inPhaseTicks.any { it in (frameTime - TICK_WINDOW_MS)..(frameTime + 5L) }
    }.map { totals[it] }
    val nonTickFrames = indices.filter { i ->
      val frameTime = frameTimes[i]
      inPhaseTicks.none { it in (frameTime - TICK_WINDOW_MS)..(frameTime + 5L) }
    }.map { totals[it] }
    fun components(p: Double): String {
      val names = listOf("input" to inputs, "layout" to layouts, "draw" to draws,
        "sync" to syncs, "issue" to issues, "swap" to swaps)
      return names.joinToString(",") { (name, values) ->
        "$name=${ms(percentile(indices.map { values[it] }, p))}"
      }
    }
    return buildString {
      append("phase=${phase.name} frames=${indices.size} elapsedMs=$elapsed ")
      append("fps=${(indices.size * 1000.0 / elapsed).roundToInt()} ")
      append("p50=${ms(percentile(total, 0.50))} p90=${ms(percentile(total, 0.90))} ")
      append("p95=${ms(percentile(total, 0.95))} p99=${ms(percentile(total, 0.99))} ")
      append("over16=${total.count { it > FRAME_BUDGET_60 }} ")
      append("over33=${total.count { it > FRAME_BUDGET_30 }} ")
      append("drawP50=${ms(percentile(draw, 0.50))} swapP50=${ms(percentile(swap, 0.50))} ")
      append("compP50=[${components(0.50)}] compP95=[${components(0.95)}] compP99=[${components(0.99)}] ")
      append("tickWindowMs=$TICK_WINDOW_MS tickFrames=${tickFrames.size} ")
      append("tickP50=${ms(percentile(tickFrames, 0.50))} tickP95=${ms(percentile(tickFrames, 0.95))} ")
      append("tickOver16=${tickFrames.count { it > FRAME_BUDGET_60 }} ")
      append("tickOver33=${tickFrames.count { it > FRAME_BUDGET_30 }} ")
      append("nonTickFrames=${nonTickFrames.size} nonTickP95=${ms(percentile(nonTickFrames, 0.95))} ")
      append("nonTickOver16=${nonTickFrames.count { it > FRAME_BUDGET_60 }} ")
      append("nonTickOver33=${nonTickFrames.count { it > FRAME_BUDGET_30 }}")
    }
  }

  private fun write(context: Context, summary: String, phases: Map<String, String> = emptyMap()) {
    runCatching {
      val root = File(context.getExternalFilesDir(null), "perf-audit").apply { mkdirs() }
      val stamp = SimpleDateFormat("yyyyMMdd-HHmmss", Locale.US).format(Date())
      val base = "$stamp-${tag.ifBlank { "scenario" }}"
      File(root, "$base.csv").writeText(
        buildString {
          appendLine("total_ns,input_ns,layout_ns,draw_ns,sync_ns,issue_ns,swap_ns")
          rows.forEach { appendLine(it) }
        },
        Charsets.UTF_8,
      )
      val text = buildString {
        appendLine(summary)
        phases.values.forEach { appendLine(it) }
      }
      File(root, "$base.txt").writeText(text, Charsets.UTF_8)
    }
  }

  private fun percentile(values: List<Long>, fraction: Double): Long {
    if (values.isEmpty()) return 0L
    val sorted = values.sorted()
    val index = ((sorted.size - 1) * fraction).roundToInt().coerceIn(0, sorted.lastIndex)
    return sorted[index]
  }

  private fun ms(nanos: Long): String = "%.1f".format(Locale.US, nanos / 1_000_000.0)

  private fun thermalStatus(context: Context): Int {
    if (Build.VERSION.SDK_INT < 29) return -1
    val power = context.getSystemService(Context.POWER_SERVICE) as? PowerManager ?: return -1
    return power.currentThermalStatus
  }

  private fun memoryPssKb(): Int {
    val info = Debug.MemoryInfo()
    Debug.getMemoryInfo(info)
    return info.totalPss
  }
}
