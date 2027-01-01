package com.leaktechnologies.eternal.ui.main

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class ArtistRelationsTest {
  @Test fun providerSpellingVariantResolvesToThePopulatedLocalProfile() {
    assertEquals("Buzsquez", ArtistRelations.canonicalName("Buszquez"))
    assertEquals("Buzsquez", ArtistRelations.canonicalName(" buzsquez "))
    assertTrue(ArtistRelations.memberOfLinks("Buzsquez").any { it.artistName == "DLB" })
    assertTrue(ArtistRelations.memberOfLinks("Buszquez").any { it.artistName == "DLB" })
    assertTrue(ArtistRelations.memberLinks("DLB").any { it.artistName == "Buzsquez" })
    assertFalse(ArtistRelations.memberLinks("DLB").any { it.artistName == "Buszquez" })
  }

  @Test fun itzyMembersResolveFromLatinArtistNames() {
    assertTrue(ArtistRelations.memberOfLinks("RYUJIN").any { it.artistName == "ITZY" })
    assertTrue(ArtistRelations.memberOfLinks("LIA").any { it.artistName == "ITZY" })
    assertTrue(ArtistRelations.memberLinks("ITZY").any { it.artistName == "Ryujin" })
  }
}
