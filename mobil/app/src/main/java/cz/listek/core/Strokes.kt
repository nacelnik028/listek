package cz.listek.core

import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.cos
import kotlin.math.floor
import kotlin.math.hypot
import kotlin.math.pow
import kotlin.math.sign
import kotlin.math.sin

/** Tahy od ruky. Pro stejné semínko vyjdou stejně jako v počítači (`src/paper.rs`). */
object Strokes {
    private const val STEP = 12f
    private const val TAU = (2 * PI).toFloat()

    /** Sloupce tahu zleva doprava, každý jako x, y horního a x, y dolního okraje. */
    fun stroke(x0: Float, x1: Float, center: Float, height: Float, seed: Int): FloatArray {
        val rng = Rng(seed)
        val rise = rng.range(2.2f, 4.2f) * if (rng.next() and 1 == 0) 1f else -1f
        val bow = rng.range(-0.8f, 0.8f)
        val rough = (height * 0.04f).coerceIn(0.15f, 0.8f)
        val slant = minOf(height * 0.14f, 3f) * rng.range(0.4f, 1f)
        val left = x0 - slant - rng.range(1f, 3f)
        val right = x1 + slant + rng.range(1f, 3f)

        val length = right - left
        val inner = floor(length / STEP).toInt()
        val xs = (0..inner).mapTo(ArrayList()) { left + it * STEP }
        if (inner > 0 && right - xs[inner] < STEP / 2) xs.removeAt(inner)
        xs += right

        val out = FloatArray(xs.size * 4)
        xs.forEachIndexed { i, x ->
            val t = (x - left) / length
            val middle = center + rise * (t - 0.5f) + bow * sin(t * PI.toFloat())
            val edge = i == 0 || i == xs.lastIndex
            val half = height / 2 * if (edge) 0.9f else 1f
            val lean = if (edge) slant else 0f
            val (a, b) = rng.range(-rough, rough) to rng.range(-rough, rough)
            out[4 * i] = x + lean
            out[4 * i + 1] = middle - half + if (edge) 0f else a
            out[4 * i + 2] = x - lean
            out[4 * i + 3] = middle + half + if (edge) 0f else b
        }
        return out
    }

    /** Začátek tahu, [t] je díl jeho délky. */
    fun trace(columns: FloatArray, t: Float): FloatArray {
        if (t <= 0f) return FloatArray(0)
        if (t >= 1f) return columns
        fun x(i: Int) = (columns[4 * i] + columns[4 * i + 2]) / 2
        val last = columns.size / 4 - 1
        val end = x(0) + (x(last) - x(0)) * t
        var full = 1
        while (full < last && x(full) < end) full++
        val rest = (end - x(full - 1)) / (x(full) - x(full - 1))
        val out = columns.copyOf(4 * full + 4)
        for (k in 0..3) {
            val a = columns[4 * (full - 1) + k]
            out[4 * full + k] = a + (columns[4 * full + k] - a) * rest
        }
        return out
    }

    /** Začátek lomené čáry z dvojic x, y. */
    fun traceLine(points: FloatArray, t: Float): FloatArray {
        if (t <= 0f) return FloatArray(0)
        if (t >= 1f) return points
        fun length(i: Int) = hypot(points[2 * i + 2] - points[2 * i], points[2 * i + 3] - points[2 * i + 1])
        val parts = points.size / 2 - 1
        var left = (0 until parts).map(::length).sum() * t
        for (i in 0 until parts) {
            val length = length(i)
            if (left <= length) {
                val part = if (length > 0) left / length else 1f
                val out = points.copyOf(2 * i + 4)
                out[2 * i + 2] = points[2 * i] + (points[2 * i + 2] - points[2 * i]) * part
                out[2 * i + 3] = points[2 * i + 1] + (points[2 * i + 3] - points[2 * i + 1]) * part
                return out
            }
            left -= length
        }
        return points
    }

    /** Kroužek tužkou kolem textu. Konce se minou a přetáhnou, delší je hranatější. */
    fun circle(x0: Float, x1: Float, center: Float, seed: Int): FloatArray {
        val letters = 9.5f
        val rng = Rng(seed)
        val half = (x1 - x0) / 2
        val power = (2 + half / 30).coerceIn(2.2f, 6f)
        val ry = rng.range(13.6f, 14.6f)
        val rx = half / (1 - (letters / ry).pow(power)).pow(1 / power) + rng.range(2f, 3.5f)
        val tilt = rng.range(0.6f, 1.6f) * if (rng.next() and 1 == 0) 1f else -1f
        val start = rng.range(3.5f, 4.3f)
        val sweep = TAU + rng.range(0.25f, 0.55f)
        val drift = rng.range(1.2f, 2.2f)
        val (phase, wobble) = rng.range(0f, TAU) to rng.range(0.2f, 0.5f)
        val middle = (x0 + x1) / 2

        val steps = minOf(28 + half / 6, 90f).toInt()
        val out = FloatArray(2 * steps + 2)
        fun bend(v: Float) = v.sign * abs(v).pow(2 / power)
        for (i in 0..steps) {
            val t = i.toFloat() / steps
            val angle = start + sweep * t
            val far = drift * t + wobble * (1 + sin(angle * 2 + phase))
            val (x, y) = bend(cos(angle)) to bend(sin(angle))
            out[2 * i] = middle + x * (rx + far)
            out[2 * i + 1] = center + y * (ry + far) + tilt * x
        }
        return out
    }

    /** Stálé semínko z textu, pro tahy v ovládání. */
    fun seedOf(text: String) = text.toByteArray().fold(-2_128_831_035) { h, b -> (h xor (b.toInt() and 0xFF)) * 16_777_619 }
}

/** Splitmix32, stejná čísla jako v počítači. */
class Rng(private var state: Int) {
    fun next(): Int {
        state += -0x61C88647
        var z = state
        z = (z xor (z ushr 16)) * 0x21F0AAAD
        z = (z xor (z ushr 15)) * 0x735A2D97
        return z xor (z ushr 15)
    }

    fun range(from: Float, to: Float) = from + (to - from) * (next() ushr 8) / (1 shl 24)
}
