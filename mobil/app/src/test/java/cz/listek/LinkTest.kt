package cz.listek

import cz.listek.core.Link
import cz.listek.core.Mark
import cz.listek.core.Notes
import cz.listek.core.Pairing
import cz.listek.core.Pen
import cz.listek.core.Sync
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import java.io.File
import java.io.IOException
import java.net.DatagramSocket
import java.net.InetAddress
import java.net.Socket

/** Mluví se skutečným Lístkem v počítači: `cargo build --example server`. */
class LinkTest {
    @get:Rule val folder = TemporaryFolder()
    private val running = mutableListOf<Process>()

    private fun start(dir: File): Pairing {
        val exe = File("../../target/debug/examples/server.exe")
        assumeTrue("Chybí zkušební server", exe.exists())
        val process = ProcessBuilder(exe.path, dir.path).redirectError(ProcessBuilder.Redirect.INHERIT).start()
        running += process
        return Pairing.parse(process.inputStream.bufferedReader().readLine())!!
    }

    @After
    fun stop() = running.forEach { it.outputStream.close(); it.waitFor() }

    private fun connect(pairing: Pairing) = Link.connect(pairing, "Zkušební mobil") { Socket() }

    @Test
    fun notesTravelThroughTheRealLink() {
        val dir = folder.newFolder("počítač")
        val pairing = start(dir)
        val phone = Notes(folder.newFolder("mobil"))
        val marks = listOf(Mark(3, 8, Pen.Pink, -2))
        phone.save("2027-01-01 12.00.00.txt", "😀 žlutý\n[ ] kůň \"a/b\\c\"", marks, null)
        File(dir, "Z počítače.txt").writeText("\uFEFFprvní\r\ndruhý 😀")
        val sync = Sync(phone)
        connect(pairing).use {
            assertTrue(it.computer.isNotEmpty())
            sync.round(it)
            sync.round(it)
        }
        assertEquals("😀 žlutý\n[ ] kůň \"a/b\\c\"", File(dir, "2027-01-01 12.00.00.txt").readText())
        assertEquals("první\ndruhý 😀", phone["Z počítače.txt"]!!.text)
        assertTrue(phone.all().all { it.synced })

        // Zpátky po restartu obou stran: nic se nemění, zvýraznění sedí.
        val again = Notes(folder.newFolder("druhý mobil"))
        connect(pairing).use { Sync(again).round(it) }
        assertEquals(marks, again["2027-01-01 12.00.00.txt"]!!.marks)

        again.delete("Z počítače.txt")
        connect(pairing).use { Sync(again).round(it); sync.round(it) }
        assertNull(phone["Z počítače.txt"])
        assertTrue(File(dir, "Koš/Z počítače.txt").exists())
    }

    @Test
    fun onlyThePairedComputerIsTrusted() {
        val (one, two) = start(folder.newFolder("a")) to start(folder.newFolder("b"))
        assertThrows(IOException::class.java) { connect(two.copy(cert = one.cert)) }
        assertThrows(IOException::class.java) { connect(one.copy(token = two.token)) }
        connect(one).close()
    }

    @Test
    fun computerIsFoundAfterItsAddressChanges() {
        val pairing = start(folder.newFolder("a"))
        val moved = pairing.copy(addresses = listOf("127.0.0.9"))
        val here = listOf(InetAddress.getByName("127.0.0.1"))
        val found = DatagramSocket().use { moved.search(it, here) }!!
        assertEquals(listOf("127.0.0.1", "127.0.0.9"), found.addresses)
        connect(found).close()
        val stranger = moved.copy(cert = "0".repeat(64))
        assertNull(DatagramSocket().use { stranger.search(it, here, 300) })
    }

    @Test
    fun codeIsReadStrictly() {
        val (cert, token) = "AB".repeat(32) to "CD".repeat(16)
        val good = Pairing.parse("LISTEK1:192.168.1.20+10.0.0.1:47821:$cert:$token")
        assertNotNull(good)
        assertEquals(listOf("192.168.1.20", "10.0.0.1"), good!!.addresses)
        assertEquals(good, Pairing.load(good.store()))
        for (bad in listOf(
            "", "https://example.com", "LISTEK2:1.1.1.1:1:$cert:$token", "LISTEK1:1.1.1.1:99999:$cert:$token",
            "LISTEK1:1.1.1.1:47821:AB:$token", "LISTEK1:1.1.1.1:47821:$cert:", "LISTEK1:zlo.example:47821:$cert:$token",
            "LISTEK1:1.1.1.300:47821:$cert:$token", "LISTEK1:1.1.1.1:47821:$cert:$token:x",
        )) assertNull(bad, Pairing.parse(bad))
        // Počítač bez sítě má adresu doplnit hledání.
        assertEquals(emptyList<String>(), Pairing.parse("LISTEK1::47821:$cert:$token")!!.addresses)
    }
}
