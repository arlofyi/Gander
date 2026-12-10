package fyi.arlo.gander.core.data.browse

import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import org.junit.Assert.assertEquals
import org.junit.Assume.assumeTrue
import org.junit.Test
import java.io.File

/**
 * The Kotlin [FileTypeGroup] table against `protocol/test-vectors/filetypes.json`, the table the
 * host's `gander-core::filetypes` publishes (spec 2026-12-10, Part 2). Gradle passes the path as
 * `gander.fileTypeVectors`. Skipped while the file does not exist yet (the host package S1 adds it);
 * after the merge a drift between host and phone fails here.
 *
 * Accepted shapes: `{"groups": {"image": ["jpg", ...], ...}}` or
 * `{"groups": [{"id"|"group"|"name": "image", "extensions": [...]}, ...]}`, optionally with
 * `version` and other fields.
 */
class FileTypeVectorsTest {
    private val file: File? by lazy {
        System.getProperty("gander.fileTypeVectors")?.let(::File)?.takeIf { it.isFile }
    }

    @Test
    fun theKotlinGroupsAreTheHostGroups() {
        val vectors = file
        assumeTrue("protocol/test-vectors/filetypes.json is not there yet", vectors != null)
        val root = Json.parseToJsonElement(vectors!!.readText(Charsets.UTF_8)).jsonObject
        val groups = parse(root["groups"] ?: error("filetypes.json has no groups"))
        assertEquals("group names", FileTypeGroup.entries.map { it.wire }.toSet(), groups.keys)
        for (group in FileTypeGroup.entries) {
            assertEquals("extensions of ${group.wire}", groups.getValue(group.wire), group.extensions)
        }
    }

    private fun parse(element: JsonElement): Map<String, Set<String>> = when (element) {
        is JsonObject -> element.mapValues { (_, v) -> v.extensions() }
        is JsonArray -> element.associate { item ->
            val o = item.jsonObject
            val name = (o["id"] ?: o["group"] ?: o["name"] ?: o["type"])?.jsonPrimitive?.content
                ?: error("group without a name: $o")
            name to (o["extensions"] ?: o["ext"] ?: error("group $name without extensions")).extensions()
        }
        else -> error("unexpected groups: $element")
    }

    private fun JsonElement.extensions(): Set<String> =
        jsonArray.map { it.jsonPrimitive.content.lowercase().removePrefix(".") }.toSet()
}
