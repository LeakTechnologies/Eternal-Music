package com.leaktechnologies.eternal.ui.theme

import org.junit.Assert.assertEquals
import org.junit.Test

class FontChoiceTest {
  @Test fun instrumentSansIsDefaultWhileRobotoStaysSelectable() {
    assertEquals(FontChoice.InstrumentSans, FontChoice.Default)
    assertEquals("instrument-sans", FontChoice.Default.id)
    assertEquals(FontChoice.InstrumentSans, FontChoice.from(null))
    assertEquals(FontChoice.Roboto, FontChoice.from("roboto"))
  }
}
