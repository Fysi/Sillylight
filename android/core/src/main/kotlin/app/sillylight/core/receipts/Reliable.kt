package app.sillylight.core.receipts

import app.sillylight.core.api.Bin
import app.sillylight.core.api.Reliability
import kotlin.math.abs
import kotlin.math.sqrt

/** With fewer days than this a percentage says more about luck than about us. The server uses the same number. */
const val ENOUGH_DAYS = 30

val Reliability.hasEnoughDays: Boolean get() = days >= ENOUGH_DAYS

/** The one to open with: our own live record once it means something, and until then whichever has the most days. */
fun List<Reliability>.best(): Reliability? = firstOrNull { !it.replayed && it.hasEnoughDays } ?: maxByOrNull { it.days }

/** The bin that comes closest to the question everyone asks: does 70% mean 70%? */
fun Reliability.nearestTo(saidPct: Double): Bin? = bins.filter { it.of > 0 }.minByOrNull { abs(it.saidPct - saidPct) }

val Bin.happenedPct: Double? get() = if (of > 0) 100.0 * happened / of else null

/**
 * Where the true rate probably lies, in percent: wide for a bin with few days in it, narrow for one with many.
 *
 * Wilson's interval at 80%, which keeps its shape for small counts and near 0 and 100%. Places share their weather, so
 * a wet day with a hundred gauges is one wet day: a bin counts as its share of the days and never as more. That is our
 * judgement and on the careful side.
 */
fun Reliability.probably(bin: Bin): ClosedFloatingPointRange<Double>? {
    val rate = bin.happenedPct?.div(100.0) ?: return null
    val n = bin.of * minOf(1.0, days.toDouble() / bins.sumOf { it.of })
    if (n <= 0) return null
    val square = Z_80 * Z_80
    val middle = (rate + square / (2 * n)) / (1 + square / n)
    val half = Z_80 / (1 + square / n) * sqrt(rate * (1 - rate) / n + square / (4 * n * n))
    return 100 * (middle - half).coerceAtLeast(0.0)..100 * (middle + half).coerceAtMost(1.0)
}

private const val Z_80 = 1.2816
