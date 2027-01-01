package cz.listek.core

enum class Put { DONE, CHANGED, REFUSED }

/** Lístek tak, jak ho poslal počítač. */
data class Full(val id: String, val text: String, val marks: List<Mark>, val modified: Long, val hash: String) {
    fun toNote() = Note(id, text, marks, modified, hash, false)
}

/** Otisky všech lístků v počítači. */
data class Listing(val digest: String, val notes: Map<String, String>)

/** Co mobil po počítači chce. Popis je v `mobil/SPOJENI.md`. */
interface Computer {
    /** `null`: seznam je pořád stejný jako [known]. */
    fun list(known: String?): Listing?
    fun get(ids: List<String>): List<Full>

    /** Uloží lístek, jen když v počítači vypadá jako [expect]. `null`: ještě tam být nemá. */
    fun put(note: Note, expect: String?): Put

    /** Přesune lístek do koše, jen když v počítači vypadá jako [expect]. */
    fun delete(id: String, expect: String): Boolean
}

/**
 * Srovnání mobilu s počítačem. Kdo změnil co, se pozná podle [Note.base]: otisku podoby,
 * na které se obě strany naposledy shodly. Spojení může kdykoli spadnout, další kolo naváže.
 */
class Sync(private val notes: Notes) {
    /** Seznam z počítače, který už je celý vyřízený. */
    private var known: String? = null

    /** Otisky podob, které počítač nechce. Nemá smysl je posílat pořád dokola. */
    private val refused = HashSet<String>()

    fun round(pc: Computer) {
        repeat(ROUNDS) {
            val listing = pc.list(known)
            if (listing != null) {
                known = null
                if (!pull(pc, listing.notes)) return@repeat
                known = listing.digest
            }
            if (push(pc)) return
        }
    }

    /** Vezme změny z počítače. `false`: něco se pod rukama změnilo a je potřeba další kolo. */
    private fun pull(pc: Computer, server: Map<String, String>): Boolean {
        val local = notes.everything().associateBy { it.id }
        var steady = true

        // Prázdná složka bývá spíš odpojený disk než úklid. Lístky z mobilu ji zase naplní.
        val emptied = server.isEmpty() && local.values.count { it.synced } >= SUSPICIOUS
        for (mine in local.values) {
            if (mine.id in server || mine.base == null) continue
            val gone = mine.deleted || mine.synced && !emptied
            steady = notes.swap(mine.id, mine, if (gone) null else mine.copy(base = null)) && steady
        }

        val wanted = server.filter { (id, hash) ->
            val mine = local[id]
            if (mine != null && mine.base != hash && mine.hash == hash) {
                steady = notes.swap(id, mine, mine.copy(base = hash)) && steady
            }
            mine == null || mine.base != hash && mine.hash != hash
        }
        for (ids in wanted.keys.chunked(BATCH)) {
            val got = pc.get(ids)
            steady = steady && got.size == ids.size
            for (theirs in got) {
                val mine = local[theirs.id]
                val taken = when {
                    mine == null || mine.deleted || mine.synced || mine.hash == theirs.hash ->
                        notes.swap(theirs.id, mine, theirs.toNote())
                    else -> notes.fork(mine, theirs.toNote())
                }
                steady = taken && steady
            }
        }
        return steady
    }

    /** Pošle změny z mobilu. `false`: počítač má mezitím něco jiného. */
    private fun push(pc: Computer): Boolean {
        var steady = true
        for (mine in notes.everything()) {
            if (mine.synced || mine.hash in refused) continue
            // Od teď vypadá složka jinak. Kdyby ji někdo vrátil do staré podoby, musíme to poznat.
            known = null
            // I smazaný lístek se nejdřív pošle celý, aby v koši v počítači skončila poslední podoba.
            if (mine.base != mine.hash) {
                when (pc.put(mine, mine.base)) {
                    Put.DONE -> notes.confirm(mine.id, mine.hash)
                    Put.REFUSED -> {
                        refused += mine.hash
                        continue
                    }
                    Put.CHANGED -> {
                        steady = false
                        continue
                    }
                }
            }
            if (mine.deleted) {
                if (pc.delete(mine.id, mine.hash)) notes.buried(mine.id, mine.hash) else steady = false
            }
        }
        return steady
    }

    private companion object {
        const val ROUNDS = 5
        const val BATCH = 20
        const val SUSPICIOUS = 3
    }
}
