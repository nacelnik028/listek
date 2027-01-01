package cz.listek

import cz.listek.core.Kind
import cz.listek.core.Mark
import cz.listek.core.Motion
import cz.listek.core.Pen
import cz.listek.core.Text
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class MotionTest {
    private val motion = Motion()
    private val mark = Mark(2, 12, Pen.Yellow, 7)

    @Test
    fun newStrokeIsDrawnFromItsStart() {
        motion.follow("text textu", emptyList(), "text textu", listOf(mark))
        assertTrue(motion.advance(1000))
        assertEquals(2f, motion.reach(mark), 0.01f)
        motion.advance(1100)
        assertTrue(motion.reach(mark) in 3f..11.9f)
        assertFalse(motion.advance(2000))
        assertEquals(Float.POSITIVE_INFINITY, motion.reach(mark), 0f)
    }

    @Test
    fun movedStrokesStayStill() {
        motion.follow("text textu", listOf(mark), "x text textu", listOf(mark.copy(start = 4, end = 14)))
        assertFalse(motion.advance(1000))
    }

    @Test
    fun tickIsDrawnAndErased() {
        val (off, on) = "a\n[ ] úkol" to "a\n[x] úkol"
        motion.follow(off, emptyList(), on, emptyList())
        motion.advance(0)
        val line = Text.lines(on)[1]
        assertEquals(0f, motion.tick(line), 0.01f)
        motion.advance(500)
        assertEquals(1f, motion.tick(line), 0f)
        motion.follow(on, emptyList(), off, emptyList())
        motion.advance(1000)
        assertEquals(1f, motion.tick(line.copy(kind = Kind.TODO)), 0.01f)
    }

    @Test
    fun switchedOffMotionShowsEverythingAtOnce() {
        motion.on = false
        motion.follow("text textu", emptyList(), "text textu", listOf(mark))
        assertFalse(motion.advance(0))
        assertEquals(Float.POSITIVE_INFINITY, motion.reach(mark), 0f)
    }
}
