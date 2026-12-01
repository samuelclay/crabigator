package com.crabigator.app

internal val Session.machineGroup: String get() = machine.ifBlank { "Unknown machine" }
internal val Session.activityAt: Long get() = maxOf(stats.promptAt, stats.completionAt, stats.startedAt)

/** Rank machines once; later arrivals go after machines the user has already seen. */
internal fun retainMachineOrder(previous: List<String>, sessions: List<Session>): List<String> {
    val ranked = sessions.groupBy { it.machineGroup }.entries
        .sortedWith(compareByDescending<Map.Entry<String, List<Session>>> { entry -> entry.value.maxOf { it.activityAt } }.thenBy { it.key })
        .map { it.key }
    return previous + ranked.filterNot { it in previous }
}

internal data class SessionListGroup(val machine: String, val project: String, val sessions: List<Session>)

internal fun sessionListGroups(sessions: List<Session>, machines: List<String>, grouping: String, order: String, groupByComputer: Boolean = true): List<SessionListGroup> {
    val byMachine = sessions.groupBy { if (groupByComputer) it.machineGroup else "" }
    return (if (groupByComputer) machines else listOf("")).flatMap { machine ->
        val rows = byMachine[machine] ?: return@flatMap emptyList()
        if (grouping != "project") listOf(SessionListGroup(machine, "", rows))
        else rows.groupBy { it.repo.ifBlank { "Sessions" } }.entries.let { projects ->
            if (order == "alpha") {
                val options = BoardFilters.projectOptions(projects.map { it.key }, emptySet())
                projects.sortedWith(compareBy<Map.Entry<String, List<Session>>> {
                    BoardFilters.projectDisplayLabel(it.key, options).lowercase()
                }.thenBy { it.key.lowercase() })
            } else projects.sortedByDescending { entry -> entry.value.maxOf { it.activityAt } }
        }.map { SessionListGroup(machine, it.key, it.value) }
    }
}
