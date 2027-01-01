package cz.listek.core

import java.time.LocalDateTime
import java.time.format.DateTimeFormatter
import java.time.format.DateTimeParseException

object Dates {
    private val days = listOf("pondělí", "úterý", "středa", "čtvrtek", "pátek", "sobota", "neděle")
    private val months = listOf(
        "ledna", "února", "března", "dubna", "května", "června",
        "července", "srpna", "září", "října", "listopadu", "prosince",
    )
    private val inId = DateTimeFormatter.ofPattern("uuuu-MM-dd HH.mm.ss")
    private const val ID_LENGTH = 19

    /** Název souboru podle času založení, stejný jako v počítači. */
    fun id(at: LocalDateTime) = at.format(inId) + ".txt"

    /** Čas založení zapsaný v názvu. */
    fun created(id: String): LocalDateTime? = try {
        LocalDateTime.parse(id.take(ID_LENGTH), inId)
    } catch (_: DateTimeParseException) {
        null
    }

    fun page(at: LocalDateTime) =
        "${days[at.dayOfWeek.value - 1]} ${at.dayOfMonth}. ${months[at.monthValue - 1]} ${at.year}, ${time(at)}"

    fun short(at: LocalDateTime, now: LocalDateTime) = when {
        at.toLocalDate() == now.toLocalDate() -> time(at)
        at.toLocalDate() == now.toLocalDate().minusDays(1) -> "včera"
        at.year == now.year -> "${at.dayOfMonth}. ${at.monthValue}."
        else -> "${at.dayOfMonth}. ${at.monthValue}. ${at.year}"
    }

    fun time(at: LocalDateTime) = "%d:%02d".format(at.hour, at.minute)
}
