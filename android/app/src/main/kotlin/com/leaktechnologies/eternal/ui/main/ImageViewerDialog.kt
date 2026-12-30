package com.leaktechnologies.eternal.ui.main

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Close
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties

/**
 * A static full-screen image view. There is deliberately no zoom or pan: the
 * profile image is shown as large as the display allows and tapping dismisses it.
 */
@Composable
internal fun ImageViewerDialog(
  image: ImageBitmap,
  title: String,
  onDismiss: () -> Unit,
) {
  Dialog(
    onDismissRequest = onDismiss,
    properties = DialogProperties(usePlatformDefaultWidth = false),
  ) {
    Box(
      Modifier
        .fillMaxSize()
        .background(Color.Black)
        .clickable(onClickLabel = "Close image") { onDismiss() },
    ) {
      Image(
        bitmap = image,
        contentDescription = if (title.isBlank()) "Enlarged image" else "Enlarged $title",
        contentScale = ContentScale.Fit,
        modifier = Modifier
          .fillMaxSize()
          .padding(start = 16.dp, end = 16.dp, top = 48.dp, bottom = 64.dp),
      )
      IconButton(
        onClick = onDismiss,
        modifier = Modifier.align(Alignment.TopEnd).padding(8.dp),
      ) {
        Icon(Icons.Filled.Close, contentDescription = "Close image", tint = Color.White)
      }
      if (title.isNotBlank()) {
        Text(
          text = title,
          color = Color.White,
          style = MaterialTheme.typography.bodyMedium,
          textAlign = TextAlign.Center,
          maxLines = 2,
          overflow = TextOverflow.Ellipsis,
          modifier = Modifier
            .align(Alignment.BottomCenter)
            .padding(start = 24.dp, end = 24.dp, bottom = 20.dp),
        )
      }
    }
  }
}
