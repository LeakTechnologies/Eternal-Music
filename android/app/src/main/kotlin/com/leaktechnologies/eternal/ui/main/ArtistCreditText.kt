package com.leaktechnologies.eternal.ui.main

import androidx.compose.foundation.basicMarquee
import androidx.compose.foundation.text.ClickableText
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.leaktechnologies.eternal.data.CatalogTrack

private const val ARTIST_CREDIT_TAG = "artist-credit"

/**
 * Draws the ordered credits with each identity carrying its own click target.
 * Raw library strings are never used as the presentation separator when the
 * API supplied structured credits.
 */
@Suppress("DEPRECATION")
@Composable
internal fun ArtistCreditText(
  track: CatalogTrack,
  style: TextStyle,
  color: Color,
  onOpenArtist: (String) -> Unit,
  modifier: Modifier = Modifier,
  maxLines: Int = Int.MAX_VALUE,
  scrollOnOverflow: Boolean = false,
) {
  val credits = performerCredits(track)
  val fallback = displayArtist(track).ifBlank { "Unknown artist" }
  val annotated = remember(track, credits, fallback) {
    buildAnnotatedString {
      if (credits.isEmpty()) {
        append(fallback)
      } else {
        credits.forEachIndexed { index, credit ->
          val label = displayCreditText(
            credit.creditedName.ifBlank { credit.name }.ifBlank { fallback },
          )
          val start = length
          append(label)
          addStringAnnotation(ARTIST_CREDIT_TAG, credit.name.ifBlank { label }, start, length)
          addStyle(
            SpanStyle(color = color, textDecoration = TextDecoration.Underline),
            start,
            length,
          )
          if (index + 1 < credits.size) {
            append(displayCreditJoin(credit.joinPhrase).ifBlank { " \u00b7 " })
          }
        }
      }
    }
  }
  var overflowed by remember(track, credits) { mutableStateOf(false) }
  val scrolling = scrollOnOverflow && overflowed
  ClickableText(
    text = annotated,
    modifier = modifier.then(
      if (scrolling) {
        Modifier.basicMarquee(
          iterations = Int.MAX_VALUE,
          initialDelayMillis = 1_200,
          repeatDelayMillis = 2_000,
          velocity = 30.dp,
        )
      } else {
        Modifier
      },
    ),
    style = style.copy(color = color),
    softWrap = !scrolling,
    overflow = if (scrolling) TextOverflow.Clip else TextOverflow.Ellipsis,
    maxLines = if (scrolling) 1 else maxLines,
    onTextLayout = { layout ->
      if (scrollOnOverflow && !overflowed && layout.hasVisualOverflow) {
        overflowed = true
      }
    },
    onClick = { offset ->
      annotated.getStringAnnotations(ARTIST_CREDIT_TAG, offset, offset)
        .firstOrNull()
        ?.let { credit -> onOpenArtist(credit.item) }
    },
  )
}
