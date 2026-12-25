package app.sillylight

import androidx.annotation.XmlRes
import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.xmlpull.v1.XmlPullParser

/** Pins, patches, replies and the install's secret stay on this phone. */
@RunWith(RobolectricTestRunner::class)
class BackupTest {
    /** Like "cloud-backup include file settings.json". */
    private fun rules(@XmlRes file: Int): List<String> = buildList {
        app.resources.getXml(file).use { xml ->
            var section = ""
            while (xml.next() != XmlPullParser.END_DOCUMENT) {
                if (xml.eventType != XmlPullParser.START_TAG) continue
                if (xml.attributeCount == 0) section = xml.name
                else add("$section ${xml.name} ${xml.getAttributeValue(null, "domain")} ${xml.getAttributeValue(null, "path")}")
            }
        }
    }

    @Test fun `only the settings are backed up or moved to a new phone`() {
        assertEquals(
            listOf("cloud-backup include file settings.json", "device-transfer include file settings.json"),
            rules(R.xml.data_extraction_rules),
        )
        assertEquals(listOf("full-backup-content include file settings.json"), rules(R.xml.full_backup_content))
    }

    @Test fun `the manifest uses both files`() {
        app.assets.openXmlResourceParser("AndroidManifest.xml").use { xml ->
            while (xml.name != "application") xml.next()
            fun file(attribute: String) = xml.getAttributeResourceValue("http://schemas.android.com/apk/res/android", attribute, 0)
            assertEquals(R.xml.data_extraction_rules, file("dataExtractionRules"))
            assertEquals(R.xml.full_backup_content, file("fullBackupContent"))
        }
    }

    @Test fun `the private files are where no backup looks`() {
        val outside = File(app.noBackupFilesDir, "private").path
        app.container.replies.save("forecast", app.fixtures.reply("forecast"), Fixtures.NOW)
        val files = app.dataDir.walk().filter(File::isFile).map(File::getPath).toList()
        assertTrue("$files", files.isNotEmpty() && files.all { it.startsWith(outside) })
        assertFalse(outside.startsWith(app.filesDir.path))
    }
}
